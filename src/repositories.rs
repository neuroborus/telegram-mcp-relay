//! Synchronous, short SQLite operations. Never retain a database guard across an await.

use std::{
    fs::File,
    os::unix::fs::MetadataExt,
    path::{Component, Path},
    sync::{Arc, Weak},
    time::Duration,
};

use rusqlite::{Connection, OpenFlags, TransactionBehavior};
use rustix::{
    fs::{Mode, OFlags, open, openat},
    process::geteuid,
};
use tokio::sync::Semaphore;

use crate::{
    config::{History, Limits, Storage},
    error::AppError,
};

mod delegation;
mod registry;
pub(crate) use delegation::DelegationScope;
pub(crate) use registry::PendingRoutes;
pub use registry::{MessageRoute, RouteKind, RouteReservation, Session};
mod ingress;
pub use ingress::IngestOutcome;
pub(crate) use ingress::{IncomingObservation, IncomingReply};
mod inbox;
pub(crate) use inbox::valid_cursor_id;
pub use inbox::{ClaimedReply, InboxCursor, InboxPage, InboxReply, ReplyState, ReplyTarget};
mod processing;
pub(crate) use processing::{
    PreparedStartAck, ProcessingAction, ProcessingTransition, StartAckEffect,
};
pub use processing::{ProcessingStatus, ReconciledProcessing};
mod notices;
pub use notices::{NoticeAttempt, NoticeKind, NoticePolicy};
mod notifications;
pub(crate) use notifications::{InboxNotifications, InboxSubscription};
mod retention;
pub use retention::{CleanupBatch, CleanupSweep};
mod maintenance;
pub use maintenance::DiskUsage;
pub(crate) use maintenance::RECLAIM_PAGES;
mod attachments;
mod downloads;
mod history;
mod history_read;
pub(crate) use attachments::RetainedAttachment;
pub(crate) use downloads::{DownloadRecord, FileIdentity};
pub use history::{
    AttachmentInput, AttachmentKind, HistoryCoverage, HistoryUsage, JournalInput, MessageDirection,
    MessageSource, StoredMessage,
};
pub(crate) use history::{ConfirmedMessage, OutgoingJournal, OutgoingKind};
pub(crate) use history_read::{
    HistoryFile, HistoryPosition, HistoryRecord, HistoryScan, ScanDecision,
};

const SCHEMA_VERSION: i64 = 14;
const APPLICATION_ID: i64 = 0x544d4352; // TMCR

/// One private connection; services will expose narrowly scoped transactions, not raw SQL.
pub struct Database {
    connection: Connection,
    files: maintenance::DatabaseFiles,
    main_file_limit_bytes: u64,
    registry: registry::RegistryPolicy,
    history: History,
    reserved_history: Arc<history::ReservedHistory>,
    reserved_routes: Arc<registry::ReservedRoutes>,
    pending_routes: Vec<Weak<String>>,
    pub(crate) poll_admission: Arc<Semaphore>,
    pub(crate) notice_admission: Arc<Semaphore>,
    pub(crate) cleanup_admission: Arc<Semaphore>,
    pub(crate) inbox_notifications: InboxNotifications,
}

impl Database {
    /// Open in an existing private owned directory, initializing only an empty database.
    /// Ancestor directories must be trusted; existing permissions are never repaired.
    pub fn open(settings: &Storage, limits: &Limits) -> Result<Self, AppError> {
        Self::open_with_history(settings, limits, &History::default(), false)
    }

    /// Authenticated opt-in is checked again for library callers, before opening storage.
    pub fn open_with_history(
        settings: &Storage,
        limits: &Limits,
        history: &History,
        authenticated: bool,
    ) -> Result<Self, AppError> {
        history.validate(settings, limits, authenticated)?;
        let registry = registry::RegistryPolicy::new(settings, limits)?;
        let inbox_notifications = InboxNotifications::new(limits)?;
        if !(1_048_576..=1_073_741_824).contains(&settings.max_database_bytes) {
            return Err(AppError::InvalidConfig("storage.max_database_bytes"));
        }
        let files = protected_file(&settings.path)?;
        if files
            .database
            .metadata()
            .map_err(|_| AppError::StorageUnavailable)?
            .len()
            > u64::from(settings.max_database_bytes)
        {
            return Err(AppError::StorageCapacity);
        }
        let mut connection = Connection::open_with_flags(
            &settings.path,
            OpenFlags::SQLITE_OPEN_READ_WRITE
                | OpenFlags::SQLITE_OPEN_NO_MUTEX
                | OpenFlags::SQLITE_OPEN_NOFOLLOW,
        )?;
        connection.busy_timeout(Duration::from_millis(100))?;
        connection.set_prepared_statement_cache_capacity(8);
        check_schema(&connection)?;
        connection.execute_batch(
            "PRAGMA foreign_keys = ON;
             PRAGMA trusted_schema = OFF;
             PRAGMA synchronous = FULL;
             PRAGMA cache_size = -512;
             PRAGMA mmap_size = 0;
             PRAGMA temp_store = MEMORY;
             PRAGMA journal_size_limit = 0;",
        )?;
        let mode: String =
            connection.query_row("PRAGMA journal_mode = DELETE", [], |r| r.get(0))?;
        if mode != "delete" {
            return Err(AppError::StorageFailure);
        }
        let page_size: u32 = connection.pragma_query_value(None, "page_size", |r| r.get(0))?;
        let pages = settings.max_database_bytes / page_size;
        let actual: u32 =
            connection.query_row(&format!("PRAGMA max_page_count = {pages}"), [], |r| {
                r.get(0)
            })?;
        if actual > pages {
            return Err(AppError::StorageCapacity);
        }
        initialize(&mut connection)?;
        delegation::initialize_active_grants(&connection)?;
        // A restart cannot prove continuous observation, even when capture stays enabled.
        connection.execute(
            "UPDATE history_coverage SET has_gaps = 1 WHERE observed_from IS NOT NULL",
            [],
        )?;
        Ok(Self {
            connection,
            files,
            main_file_limit_bytes: u64::from(pages) * u64::from(page_size),
            registry,
            history: history.clone(),
            reserved_routes: Arc::default(),
            reserved_history: Arc::default(),
            pending_routes: Vec::new(),
            poll_admission: Arc::new(Semaphore::new(1)),
            notice_admission: Arc::new(Semaphore::new(1)),
            cleanup_admission: Arc::new(Semaphore::new(1)),
            inbox_notifications,
        })
    }

    /// Read the committed schema version without exposing a connection to callers.
    pub fn schema_version(&self) -> Result<i64, AppError> {
        Ok(self
            .connection
            .pragma_query_value(None, "user_version", |r| r.get(0))?)
    }
}

fn check_schema(connection: &Connection) -> Result<i64, AppError> {
    let (version, application, empty): (i64, i64, bool) = connection.query_row(
        "SELECT user_version, application_id,
         NOT EXISTS(SELECT 1 FROM sqlite_schema WHERE name NOT GLOB 'sqlite_*')
         FROM pragma_user_version, pragma_application_id",
        [],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
    )?;
    match (version, application, empty) {
        (0, 0, true) | (1..=SCHEMA_VERSION, APPLICATION_ID, false) => Ok(version),
        _ => Err(AppError::UnsupportedSchema(version)),
    }
}

fn initialize(connection: &mut Connection) -> Result<(), AppError> {
    if check_schema(connection)? == SCHEMA_VERSION {
        return initialize_schema(connection);
    }
    // SQLite's table-rebuild procedure requires FK actions disabled before BEGIN.
    // The private connection is never exposed in this state. Validate all references
    // before commit and restore enforcement after success or rollback.
    connection.pragma_update(None, "foreign_keys", false)?;
    let result = initialize_schema(connection);
    let restored = connection
        .pragma_update(None, "foreign_keys", true)
        .map_err(AppError::from);
    result.and(restored)
}

fn initialize_schema(connection: &mut Connection) -> Result<(), AppError> {
    // SQLite ignores this initialization setting inside a transaction. Set it before DDL.
    if check_schema(connection)? == 0 {
        connection.pragma_update(None, "auto_vacuum", 2)?;
    }
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    // Recheck under the write lock: another opener may have initialized the file meanwhile.
    let version = check_schema(&transaction)?;
    if version == 0 {
        transaction.execute_batch(include_str!("repositories/schema.sql"))?;
        transaction.pragma_update(None, "application_id", APPLICATION_ID)?;
    }
    if version < 2 {
        transaction.execute_batch(include_str!("repositories/ingress.sql"))?;
    }
    if version < 3 {
        transaction.execute_batch(include_str!("repositories/inbox.sql"))?;
    }
    if version < 4 {
        transaction.execute_batch(include_str!("repositories/processing.sql"))?;
    }
    if version < 5 {
        transaction.execute_batch(include_str!("repositories/notices.sql"))?;
    }
    if version < 6 {
        transaction.execute_batch(include_str!("repositories/retention.sql"))?;
    }
    if version < 7 {
        transaction.execute_batch(include_str!("repositories/presentation.sql"))?;
    }
    if version < 8 {
        transaction.execute_batch(include_str!("repositories/history.sql"))?;
    }
    if version < 9 {
        transaction.execute_batch(include_str!("repositories/observations.sql"))?;
    }
    if version < 10 {
        transaction.execute_batch(include_str!("repositories/downloads.sql"))?;
    }
    if version < 11 {
        transaction.execute_batch(include_str!("repositories/download_sizes.sql"))?;
    }
    if version < 12 {
        transaction.execute_batch(include_str!("repositories/start_ack.sql"))?;
    }
    if version < 13 {
        transaction.execute_batch(include_str!("repositories/delegation.sql"))?;
    }
    if version < 14 {
        transaction.execute_batch(include_str!("repositories/delegation_provenance.sql"))?;
    }
    transaction.pragma_update(None, "user_version", SCHEMA_VERSION)?;
    let vacuum: i64 = transaction.pragma_query_value(None, "auto_vacuum", |r| r.get(0))?;
    if vacuum != 2 {
        return Err(AppError::StorageFailure);
    }
    let invalid: bool = transaction.query_row(
        "SELECT EXISTS(SELECT 1 FROM pragma_foreign_key_check)",
        [],
        |r| r.get(0),
    )?;
    if invalid {
        return Err(AppError::StorageFailure);
    }
    transaction.commit()?;
    Ok(())
}

fn protected_file(path: &Path) -> Result<maintenance::DatabaseFiles, AppError> {
    let unavailable = || AppError::StorageUnavailable;
    if !path.is_absolute() || path.components().any(|c| matches!(c, Component::ParentDir)) {
        return Err(unavailable());
    }
    let parent = File::from(
        open(
            path.parent().ok_or_else(unavailable)?,
            OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
            Mode::empty(),
        )
        .map_err(|_| unavailable())?,
    );
    let metadata = parent.metadata().map_err(|_| unavailable())?;
    if metadata.uid() != geteuid().as_raw() || metadata.mode() & 0o077 != 0 {
        return Err(unavailable());
    }
    let name = path.file_name().ok_or_else(unavailable)?;
    let flags = OFlags::RDWR | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC;
    let fd = match openat(
        &parent,
        name,
        flags | OFlags::CREATE | OFlags::EXCL,
        Mode::RUSR | Mode::WUSR,
    ) {
        Ok(fd) => fd,
        Err(rustix::io::Errno::EXIST) => {
            openat(&parent, name, flags, Mode::empty()).map_err(|_| unavailable())?
        }
        Err(_) => return Err(unavailable()),
    };
    let file = File::from(fd);
    check_file(&file)?;
    // A pre-existing hot journal must be protected before SQLite can recover it.
    for suffix in ["-journal", "-wal", "-shm"] {
        let mut sidecar = name.to_os_string();
        sidecar.push(suffix);
        match openat(&parent, &sidecar, flags, Mode::empty()) {
            Ok(fd) => check_file(&File::from(fd))?,
            Err(rustix::io::Errno::NOENT) => (),
            Err(_) => return Err(unavailable()),
        }
    }
    let mut journal_name = name.to_os_string();
    journal_name.push("-journal");
    let mut wal_name = name.to_os_string();
    wal_name.push("-wal");
    let mut shm_name = name.to_os_string();
    shm_name.push("-shm");
    Ok(maintenance::DatabaseFiles {
        database: file,
        directory: parent,
        journal_name,
        wal_name,
        shm_name,
    })
}

fn check_file(file: &File) -> Result<(), AppError> {
    let m = file.metadata().map_err(|_| AppError::StorageUnavailable)?;
    if !m.is_file()
        || m.uid() != geteuid().as_raw()
        || m.nlink() != 1
        || m.mode() & 0o077 != 0
        || m.mode() & 0o600 != 0o600
    {
        return Err(AppError::StorageUnavailable);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Directory(std::path::PathBuf);

    impl Directory {
        fn new() -> Self {
            use std::os::unix::fs::DirBuilderExt;

            let mut random = [0; 8];
            getrandom::fill(&mut random).unwrap();
            let path = std::env::temp_dir().canonicalize().unwrap().join(format!(
                "migration-test-{:016x}",
                u64::from_ne_bytes(random)
            ));
            std::fs::DirBuilder::new()
                .mode(0o700)
                .create(&path)
                .unwrap();
            Self(path)
        }
    }

    impl Drop for Directory {
        fn drop(&mut self) {
            std::fs::remove_dir_all(&self.0).unwrap();
        }
    }

    #[test]
    fn delegation_replacement_expiry_cleanup_and_restart_preserve_generation_fences() {
        let directory = Directory::new();
        let settings = Storage {
            path: directory.0.join("test.sqlite"),
            session_ttl_days: 1,
            ..Storage::default()
        };
        let limits = Limits {
            sessions: 1,
            ..Limits::default()
        };
        let mut db = Database::open(&settings, &limits).unwrap();
        let session = db
            .register_session(None, None, "Synthetic", Some("test"), 100)
            .unwrap();
        let scope = DelegationScope {
            chat_id: -101,
            sender_user_id: 7,
            workspace_id: "fixture".into(),
            edit_files: true,
            local_commit: false,
        };
        let key = &session.session_key;
        let first = db
            .grant_delegation(key, &scope, session.expires_at + 1, 100)
            .unwrap();
        assert_eq!(first, (1, session.expires_at));
        let commit_scope = DelegationScope {
            edit_files: false,
            local_commit: true,
            ..scope
        };
        let second = db.grant_delegation(key, &commit_scope, 200, 101).unwrap();
        assert_eq!(second, (2, 200));
        let saved: (i64, u64, String, bool, bool) = db
            .connection
            .query_row(
                "SELECT chat_id, sender_user_id, workspace_id, edit_files, local_commit
             FROM temp.delegation_grants WHERE session_key = ?1",
                [key],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
            )
            .unwrap();
        assert_eq!(saved, (-101, 7, "fixture".into(), false, true));

        assert_eq!(
            db.cleanup_batch(&mut CleanupSweep::new(200).unwrap())
                .unwrap()
                .removed,
            1
        );
        assert_eq!(
            db.grant_delegation(key, &commit_scope, i64::MAX, 201)
                .unwrap()
                .0,
            3
        );
        drop(db);

        let mut db = Database::open(&settings, &limits).unwrap();
        assert!(!db.revoke_delegation(key).unwrap());
        let fourth = db
            .grant_delegation(key, &commit_scope, i64::MAX, 202)
            .unwrap();
        assert_eq!(fourth, (4, session.expires_at));
        db.register_session(None, Some(key), "Resumed", None, 203)
            .unwrap();
        let unchanged_expiry: i64 = db
            .connection
            .query_row(
                "SELECT expires_at FROM temp.delegation_grants WHERE session_key = ?1",
                [key],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(unchanged_expiry, fourth.1);
        assert!(db.revoke_delegation(key).unwrap());
        let resumed = db.session(key).unwrap();
        let fifth = db
            .grant_delegation(key, &commit_scope, i64::MAX, session.expires_at)
            .unwrap();
        assert_eq!(fifth, (5, resumed.expires_at));
        let retired = db
            .cleanup_batch(&mut CleanupSweep::new(resumed.expires_at).unwrap())
            .unwrap();
        assert!(retired.complete);
        assert_eq!(retired.removed, 2);
        assert_eq!(db.session(key), Err(AppError::SessionNotFound));
    }

    #[test]
    fn delegation_capacity_and_generation_exhaustion_preserve_existing_grant() {
        let directory = Directory::new();
        let settings = Storage {
            path: directory.0.join("test.sqlite"),
            ..Storage::default()
        };
        let mut db = Database::open(&settings, &Limits::default()).unwrap();
        let session = db
            .register_session(None, None, "Synthetic", Some("test"), 100)
            .unwrap();
        let other = db
            .register_session(None, None, "Other synthetic", Some("test"), 100)
            .unwrap();
        drop(db);
        let limits = Limits {
            sessions: 1,
            ..Limits::default()
        };
        let mut db = Database::open(&settings, &limits).unwrap();
        let scope = DelegationScope {
            chat_id: -101,
            sender_user_id: 7,
            workspace_id: "fixture".into(),
            edit_files: true,
            local_commit: false,
        };
        db.connection
            .execute(
                "UPDATE telegram_cursor SET delegation_generation = 9007199254740989",
                [],
            )
            .unwrap();
        let key = &session.session_key;
        assert_eq!(
            db.grant_delegation(key, &scope, 200, 101).unwrap(),
            (9_007_199_254_740_990, 200)
        );
        assert_eq!(
            db.grant_delegation(&other.session_key, &scope, 200, 101),
            Err(AppError::StorageCapacity)
        );
        assert_eq!(
            db.grant_delegation(key, &scope, 200, 101).unwrap(),
            (9_007_199_254_740_991, 200)
        );
        assert_eq!(
            db.grant_delegation(key, &scope, 300, 102),
            Err(AppError::StorageCapacity)
        );
        assert!(db.revoke_delegation(key).unwrap());
        assert!(!db.revoke_delegation(key).unwrap());
    }

    #[test]
    fn completed_downloads_charge_only_actual_payload_to_the_total_budget() {
        let directory = Directory::new();
        let settings = Storage {
            path: directory.0.join("test.sqlite"),
            ..Storage::default()
        };
        let mut database = Database::open(&settings, &Limits::default()).unwrap();
        let root = FileIdentity {
            device: "0000000000000001".into(),
            inode: "0000000000000002".into(),
        };
        let file = FileIdentity {
            device: root.device.clone(),
            inode: "0000000000000003".into(),
        };
        let policy = crate::config::Downloads {
            max_file_bytes: 1_024,
            max_total_bytes: 1_025,
            ..Default::default()
        };
        let reserve = |db: &mut Database| {
            db.reserve_download(&root, &policy, None, 1_000, (u64::MAX, 4_096, u64::MAX))
        };
        let first = reserve(&mut database).unwrap();
        assert_eq!(
            reserve(&mut database).unwrap_err(),
            AppError::DownloadCapacity
        );
        database.own_download_inode(&first.id, &file).unwrap();
        let completed = database
            .complete_download(&first.id, 1, 4_096, 1_000, 10)
            .unwrap();
        assert_eq!(
            (completed.actual_bytes, completed.disk_bytes),
            (Some(1), 4_096)
        );
        let second = reserve(&mut database).unwrap();
        assert_eq!(second.reserved_bytes, 1_024);
        assert_eq!(
            reserve(&mut database).unwrap_err(),
            AppError::DownloadCapacity
        );
    }

    #[test]
    fn download_records_account_for_retained_sizes_through_local_ceiling() {
        let directory = Directory::new();
        let settings = Storage {
            path: directory.0.join("test.sqlite"),
            ..Storage::default()
        };
        let mut database = Database::open(&settings, &Limits::default()).unwrap();
        let root = FileIdentity {
            device: "0000000000000001".into(),
            inode: "0000000000000002".into(),
        };
        let ceiling = 4_u64 << 30;
        let policy = crate::config::Downloads {
            max_file_bytes: ceiling,
            max_total_bytes: 2 * ceiling,
            ..Default::default()
        };
        for (retained, expected) in [
            (None, ceiling),
            (Some(ceiling + 1), ceiling),
            (Some(123), 123),
            (Some(0), 0),
        ] {
            let record = database
                .reserve_download(&root, &policy, retained, 1_000, (u64::MAX, 4_096, 1))
                .unwrap();
            assert_eq!(record.reserved_bytes, expected);
            assert!(record.disk_bytes > expected);
            database.own_download_inode(&record.id, &root).unwrap();
            let completed = database
                .complete_download(&record.id, expected, record.disk_bytes, 1_000, 10)
                .unwrap();
            assert_eq!(completed.actual_bytes, Some(expected));
            assert_eq!(completed.expires_at, 11_000);
            assert_eq!(
                database.cap_download_expiry(&record.id, 2_000, 1_001),
                Ok(2_000)
            );
            database.retire_download(&record.id).unwrap();
            database.forget_download(&record.id).unwrap();
        }
    }

    #[test]
    fn migration_failure_rolls_back_tables_cursor_and_version() {
        let directory = Directory::new();
        let mut connection = Connection::open(directory.0.join("test.sqlite")).unwrap();
        // Exhaust pages partway through DDL, rather than fail before the transaction starts.
        connection
            .pragma_update(None, "max_page_count", 20)
            .unwrap();
        assert_eq!(initialize(&mut connection), Err(AppError::StorageCapacity));
        assert_eq!(
            connection
                .pragma_query_value::<i64, _>(None, "foreign_keys", |r| r.get(0))
                .unwrap(),
            1
        );
        let tables: i64 = connection
            .query_row(
                "SELECT count(*) FROM sqlite_schema WHERE type = 'table'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(tables, 0);
        assert_eq!(check_schema(&connection).unwrap(), 0);
        connection
            .pragma_update(None, "max_page_count", 1024)
            .unwrap();
        initialize(&mut connection).unwrap();
        assert_eq!(check_schema(&connection).unwrap(), SCHEMA_VERSION);
    }

    #[test]
    fn v10_download_migration_preserves_records_at_the_page_cap() {
        let directory = Directory::new();
        let mut connection = Connection::open(directory.0.join("test.sqlite")).unwrap();
        connection
            .pragma_update(None, "temp_store", "MEMORY")
            .unwrap();
        initialize(&mut connection).unwrap();
        connection
            .execute_batch(
                "ALTER TABLE message_routes DROP COLUMN delegation_generation;
                 ALTER TABLE replies DROP COLUMN delegation_generation;
                 ALTER TABLE replies DROP COLUMN delegation_sender_user_id;
                 ALTER TABLE telegram_cursor DROP COLUMN delegation_generation;
                 ALTER TABLE replies DROP COLUMN start_ack_text;
                 ALTER TABLE replies DROP COLUMN start_ack_state;
                 DROP TABLE download_records;
                 PRAGMA user_version = 10;",
            )
            .unwrap();
        connection
            .execute_batch(include_str!("repositories/downloads.sql"))
            .unwrap();
        let states = [
            ("reserved", None, None),
            ("writing", Some("0000000000000003"), None),
            ("complete", Some("0000000000000004"), Some(9)),
            ("retiring", Some("0000000000000005"), None),
        ];
        let transaction = connection.transaction().unwrap();
        for index in 0..1024 {
            let (state, file_inode, actual) = states[index % states.len()];
            let id = (index * 577) % 1024;
            transaction
                .execute(
                    "INSERT INTO download_records VALUES
                     (?1, '0000000000000001', '0000000000000002',
                      CASE WHEN ?2 IS NOT NULL THEN '0000000000000001' END,
                      ?2, ?3, 20000000, 20004864, ?4, 1000, 2000)",
                    rusqlite::params![format!("{id:064x}"), file_inode, state, actual],
                )
                .unwrap();
        }
        transaction.commit().unwrap();
        // Compact the fixture so it has neither free pages nor slack from index splits.
        connection.execute_batch("VACUUM").unwrap();
        let pages: u32 = connection
            .pragma_query_value(None, "page_count", |row| row.get(0))
            .unwrap();
        let free: u32 = connection
            .pragma_query_value(None, "freelist_count", |row| row.get(0))
            .unwrap();
        assert_eq!(free, 0);
        let cap: u32 = connection
            .query_row(&format!("PRAGMA max_page_count = {pages}"), [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(cap, pages);

        let read_rows = |connection: &Connection| {
            connection
                .prepare(
                    "SELECT json_array(download_id, root_device, root_inode, file_device,
                             file_inode, state, reserved_bytes, disk_bytes, actual_bytes,
                             created_at, expires_at) FROM download_records ORDER BY download_id",
                )
                .unwrap()
                .query_map([], |row| row.get::<_, String>(0))
                .unwrap()
                .collect::<Result<Vec<_>, _>>()
                .unwrap()
        };
        let before = read_rows(&connection);
        // The download table rebuild must still fit at the original page cap.
        let transaction = connection
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .unwrap();
        transaction
            .execute_batch(include_str!("repositories/download_sizes.sql"))
            .unwrap();
        assert_eq!(read_rows(&transaction), before);
        transaction.rollback().unwrap();

        // The full upgrade also grows sqlite_schema. At the cap it must roll back
        // the download rebuild and leave the v10 database usable.
        assert_eq!(initialize(&mut connection), Err(AppError::StorageCapacity));
        assert_eq!(check_schema(&connection).unwrap(), 10);
        assert_eq!(read_rows(&connection), before);

        // Allow one schema page in this fixture and verify the full upgrade.
        let schema_cap = pages + 1;
        let cap: u32 = connection
            .query_row(
                &format!("PRAGMA max_page_count = {schema_cap}"),
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(cap, schema_cap);
        initialize(&mut connection).unwrap();
        assert_eq!(check_schema(&connection).unwrap(), SCHEMA_VERSION);
        assert_eq!(read_rows(&connection), before);
    }

    #[test]
    fn configured_page_limit_rejects_growth_without_losing_committed_rows() {
        let directory = Directory::new();
        let settings = Storage {
            path: directory.0.join("test.sqlite"),
            max_database_bytes: 1_048_576,
            ..Storage::default()
        };
        let database = Database::open(&settings, &Limits::default()).unwrap();
        database
            .connection
            .execute(
                "INSERT INTO sessions VALUES('a', NULL, 'Synthetic', 100, 100, 200, NULL)",
                [],
            )
            .unwrap();
        let result = database
            .connection
            .execute("UPDATE sessions SET title = hex(zeroblob(600000))", []);
        assert_eq!(
            result.map_err(AppError::from),
            Err(AppError::StorageCapacity)
        );
        drop(database);
        let database = Database::open(&settings, &Limits::default()).unwrap();
        let title: String = database
            .connection
            .query_row(
                "SELECT title FROM sessions WHERE session_key = 'a'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(title, "Synthetic");
    }

    #[test]
    fn disk_accounting_includes_live_rollback_journal_and_preserves_durability_settings() {
        let directory = Directory::new();
        let settings = Storage {
            path: directory.0.join("test.sqlite"),
            ..Storage::default()
        };
        let mut database = Database::open(&settings, &Limits::default()).unwrap();
        let key = database
            .register_session(None, None, "Synthetic", Some("p"), 0)
            .unwrap()
            .session_key;
        let before = database.disk_usage().unwrap();
        assert_eq!((before.journal_bytes, before.temporary_disk_bytes), (0, 0));
        database
            .connection
            .execute_batch("BEGIN IMMEDIATE; UPDATE sessions SET title = 'Changed'")
            .unwrap();
        let during = database.disk_usage().unwrap();
        let metadata = std::fs::metadata(directory.0.join("test.sqlite-journal")).unwrap();
        assert!(during.journal_bytes > 0);
        assert_eq!(during.journal_bytes, metadata.len());
        assert_eq!(during.journal_allocated_bytes, metadata.blocks() * 512);
        let metadata = std::fs::metadata(&settings.path).unwrap();
        assert_eq!(during.database_allocated_bytes, metadata.blocks() * 512);
        assert_eq!(during.database_bytes, metadata.len());
        database.connection.execute_batch("ROLLBACK").unwrap();
        assert_eq!(database.disk_usage().unwrap(), before);
        assert_eq!(database.session(&key).unwrap().title.as_str(), "Synthetic");
        database.reclaim_batch().unwrap();
        for (pragma, expected) in [
            ("synchronous", 2),
            ("auto_vacuum", 2),
            ("temp_store", 2),
            ("foreign_keys", 1),
        ] {
            assert_eq!(
                database
                    .connection
                    .pragma_query_value(None, pragma, |r| r.get::<_, i64>(0))
                    .unwrap(),
                expected
            );
        }
        let mode: String = database
            .connection
            .pragma_query_value(None, "journal_mode", |r| r.get(0))
            .unwrap();
        assert_eq!(mode, "delete");
    }

    #[test]
    fn disk_accounting_rejects_unsafe_sidecars_instead_of_reporting_zero() {
        use std::os::unix::fs::{PermissionsExt, symlink};

        let directory = Directory::new();
        let settings = Storage {
            path: directory.0.join("test.sqlite"),
            ..Storage::default()
        };
        let database = Database::open(&settings, &Limits::default()).unwrap();
        for name in ["test.sqlite-journal", "test.sqlite-wal", "test.sqlite-shm"] {
            let sidecar = directory.0.join(name);
            symlink(&settings.path, &sidecar).unwrap();
            assert_eq!(database.disk_usage(), Err(AppError::StorageUnavailable));
            std::fs::remove_file(&sidecar).unwrap();
        }
        let journal = directory.0.join("test.sqlite-journal");
        File::create(&journal)
            .unwrap()
            .set_permissions(std::fs::Permissions::from_mode(0o644))
            .unwrap();
        assert_eq!(database.disk_usage(), Err(AppError::StorageUnavailable));
        std::fs::remove_file(&journal).unwrap();
        assert_eq!(database.disk_usage().unwrap().journal_bytes, 0);
    }

    #[test]
    fn reclamation_commit_failure_rolls_back_page_moves_without_losing_valid_rows() {
        let directory = Directory::new();
        let settings = Storage {
            path: directory.0.join("test.sqlite"),
            ..Storage::default()
        };
        let mut database = Database::open(&settings, &Limits::default()).unwrap();
        let key = database
            .register_session(None, None, "Synthetic", Some("p"), 0)
            .unwrap()
            .session_key;
        // Create free overflow pages while retaining the real session row and indexes.
        database
            .connection
            .execute("UPDATE sessions SET title = hex(zeroblob(262144))", [])
            .unwrap();
        database
            .connection
            .execute("UPDATE sessions SET title = 'Synthetic'", [])
            .unwrap();
        database.connection.busy_timeout(Duration::ZERO).unwrap();
        let before = database.disk_usage().unwrap();
        assert!(before.free_pages > 32);
        let reader = Connection::open(&settings.path).unwrap();
        reader
            .execute_batch("BEGIN; SELECT count(*) FROM sessions")
            .unwrap();
        // The shared read lock permits page moves but denies the exclusive commit lock.
        // Zero busy timeout makes the failure deterministic without timing-dependent waits.
        assert_eq!(database.reclaim_batch(), Err(AppError::StorageFailure));
        assert!(database.connection.is_autocommit());
        assert_eq!(database.disk_usage().unwrap(), before);
        assert_eq!(database.session(&key).unwrap().title.as_str(), "Synthetic");
        reader.execute_batch("ROLLBACK").unwrap();
        let after = database.reclaim_batch().unwrap();
        assert_eq!(before.free_pages - after.free_pages, 32);
        assert!(after.database_bytes < before.database_bytes);
        drop(database);
        let database = Database::open(&settings, &Limits::default()).unwrap();
        assert_eq!(database.disk_usage().unwrap(), after);
        assert_eq!(database.session(&key).unwrap().title.as_str(), "Synthetic");
    }
}
