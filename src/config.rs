//! Central TOML settings, validation and protected startup secret resolution.

use std::{
    fmt,
    fs::{self, File},
    io::{self, Read},
    net::SocketAddr,
    os::unix::fs::MetadataExt,
    path::{Component, Path, PathBuf},
};

use serde::Deserialize;

use crate::error::AppError;

mod downloads;
pub(crate) use downloads::CLOUD_DOWNLOAD_BYTES;
mod mounts;
mod secrets;
pub use secrets::{Secret, Secrets};

/// Fixed final-text policy; this is deliberately not a TOML setting.
pub const OUTBOUND_SCALAR_LIMIT: usize = 1_000;
// Internal MCP transport bounds, separate from durable application sessions.
pub(crate) const MCP_SESSION_IDLE: std::time::Duration = std::time::Duration::from_secs(300);
pub(crate) const MCP_SESSION_INIT: std::time::Duration = std::time::Duration::from_secs(10);
pub(crate) const MCP_SESSION_ABANDONED: std::time::Duration = std::time::Duration::from_secs(30);
pub(crate) const MCP_SESSION_SWEEP: std::time::Duration = std::time::Duration::from_secs(1);
pub(crate) const MCP_SESSION_QUEUE: usize = 16;
pub(crate) const MCP_CONTROL_REQUESTS: usize = 1;
pub(crate) const MCP_PROCESSING_START_REQUESTS: usize = 1;
pub(crate) const INCOMING_ATTACHMENT_LIMIT: usize = 10;
const CONFIG_BYTES: usize = 65_536;
pub(crate) const LOCAL_BOT_API_FILES_ROOT: &str = "telegram.local_bot_api_files_root";
const DELEGATION_TOKEN_FILE: &str = "server.delegation_token_file";

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    pub server: Server,
    pub telegram: Telegram,
    pub delivery: Delivery,
    pub activity: Activity,
    pub storage: Storage,
    pub history: History,
    pub notifications: Notifications,
    pub files: Files,
    pub downloads: Downloads,
    pub limits: Limits,
}

impl fmt::Debug for Config {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Config([REDACTED])")
    }
}

// Keep each setting's type and default together; every section rejects unknown keys.
macro_rules! settings {
    ($name:ident { $($field:ident: $kind:ty = $default:expr),* $(,)? }) => {
        #[derive(Clone, Deserialize)]
        #[serde(default, deny_unknown_fields)]
        pub struct $name { $(pub $field: $kind,)* }
        impl Default for $name {
            fn default() -> Self { Self { $($field: $default,)* } }
        }
    };
}

settings!(Server {
    listen: SocketAddr = SocketAddr::from(([127, 0, 0, 1], 8765)),
    auth_token_env: Option<String> = None,
    auth_token_file: Option<PathBuf> = None,
    create_auth_token_file: bool = false,
    delegation_token_file: Option<PathBuf> = None,
});

impl Server {
    pub(crate) fn authenticated(&self) -> bool {
        self.auth_token_env.is_some() || self.auth_token_file.is_some()
    }

    pub(crate) fn delegation_enabled(&self) -> bool {
        self.delegation_token_file.is_some()
    }
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum BotApi {
    Cloud,
    Local,
}

settings!(Telegram {
    bot_token_env: Option<String> = None,
    bot_token_file: Option<PathBuf> = None,
    bot_api: BotApi = BotApi::Cloud,
    local_bot_api_url: Option<String> = None,
    local_bot_api_files_root: Option<PathBuf> = None,
    chat_id: i64 = 0,
    allowed_chat_ids: Vec<i64> = Vec::new(),
    allowed_user_ids: Vec<u64> = Vec::new(),
    long_poll_timeout_seconds: u64 = 45,
});

impl Telegram {
    pub(crate) fn local_bot_api_address(&self) -> Result<Option<SocketAddr>, AppError> {
        const URL: &str = "telegram.local_bot_api_url";
        match self.bot_api {
            BotApi::Cloud => {
                require(self.local_bot_api_url.is_none(), URL)?;
                require(
                    self.local_bot_api_files_root.is_none(),
                    LOCAL_BOT_API_FILES_ROOT,
                )?;
                Ok(None)
            }
            BotApi::Local => {
                // Parse the raw authority as an IP socket. URL parsers can normalize away
                // paths, infer a port, or interpret noncanonical hostnames as numeric IPs.
                let address = self
                    .local_bot_api_url
                    .as_deref()
                    .and_then(|url| url.strip_prefix("http://"))
                    .filter(|authority| !authority.contains('%'))
                    .and_then(|authority| authority.parse::<SocketAddr>().ok())
                    .filter(|address| address.ip().is_loopback() && address.port() != 0)
                    .ok_or(AppError::InvalidConfig(URL))?;
                require(
                    self.local_bot_api_files_root.is_some(),
                    LOCAL_BOT_API_FILES_ROOT,
                )?;
                Ok(Some(address))
            }
        }
    }
}

/// Default effect of a first processing start without an explicit literal `message`.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ProcessingStartAck {
    /// React with 👀 to the received message; no outbound message is created.
    Reaction,
    /// Send the generic threaded text acknowledgment.
    Message,
}

settings!(Delivery {
    wait_fallback_enabled: bool = true,
    wait_timeout_seconds: u64 = 600,
    processing_start_grace_seconds: u64 = 60,
    claim_lease_seconds: u64 = 60,
    processing_start_ack: ProcessingStartAck = ProcessingStartAck::Reaction,
});
settings!(Activity {
    typing_enabled: bool = true,
    typing_refresh_seconds: u64 = 4,
    typing_max_duration_seconds: u64 = 600,
});
settings!(Storage {
    path: PathBuf = "~/.local/state/telegram-mcp-relay/relay.sqlite".into(),
    session_ttl_days: u64 = 30,
    route_ttl_days: u64 = 30,
    reply_ttl_days: u64 = 30,
    cleanup_interval_hours: u64 = 24,
    max_database_bytes: u32 = 67_108_864,
});
settings!(Notifications {
    notify_unconfirmed_processing: bool = true,
    notify_unroutable: bool = true,
});
settings!(History {
    enabled: bool = false,
    retention_days: u64 = 30,
    max_records: u32 = 10_000,
    max_attachments: u32 = 10_000,
    max_record_bytes: u32 = 65_536,
    max_body_bytes: u32 = 8_388_608,
    max_metadata_bytes: u32 = 4_194_304,
    page_limit: u32 = 50,
    response_bytes: u32 = 65_536,
    query_bytes: u32 = 256,
    scan_records: u32 = 1_000,
});

impl History {
    pub(crate) fn validate(
        &self,
        storage: &Storage,
        limits: &Limits,
        authenticated: bool,
    ) -> Result<(), AppError> {
        for (value, max) in [
            (self.retention_days, 3_650),
            (u64::from(self.max_records), 100_000),
            (u64::from(self.max_attachments), 100_000),
            (u64::from(self.max_record_bytes), 1_048_576),
            (u64::from(self.max_body_bytes), 1_073_741_824),
            (u64::from(self.max_metadata_bytes), 1_073_741_824),
            (u64::from(self.page_limit), 100),
            (u64::from(self.response_bytes), 1_048_576),
            (u64::from(self.query_bytes), 4_096),
            (u64::from(self.scan_records), 10_000),
        ] {
            require(value > 0 && value <= max, "history budgets")?;
        }
        require(!self.enabled || authenticated, "history authentication")?;
        require(
            !self.enabled
                || u64::from(limits.inbox_bytes)
                    + u64::from(limits.metadata_bytes)
                    + u64::from(self.max_body_bytes)
                    + u64::from(self.max_metadata_bytes)
                    < u64::from(storage.max_database_bytes),
            "history storage budget",
        )?;
        require(
            self.max_record_bytes <= self.max_body_bytes
                && self.max_record_bytes <= self.max_metadata_bytes
                && self.query_bytes <= self.response_bytes
                && self.page_limit <= self.scan_records,
            "history budgets",
        )
    }
}
settings!(Files {
    allowed_roots: Vec<PathBuf> = Vec::new(),
    max_outbound_mb: u32 = 50,
});
settings!(Downloads {
    enabled: bool = false,
    roots: Vec<PathBuf> = Vec::new(),
    max_file_bytes: u64 = CLOUD_DOWNLOAD_BYTES,
    max_total_bytes: u64 = 100_000_000,
    max_files: u32 = 64,
    concurrent: u32 = 2,
    timeout_seconds: u64 = 600,
    retention_seconds: u64 = 3_600,
    cleanup_interval_seconds: u64 = 60,
    min_free_bytes: u64 = 16_777_216,
});
settings!(Limits {
    request_bytes: u32 = 65_536,
    telegram_response_bytes: u32 = 2_097_152,
    concurrent_requests: u32 = 32,
    background_tasks: u32 = 64,
    waiters: u32 = 16,
    subscriptions: u32 = 64,
    subscription_queue: u32 = 16,
    inbox_items: u32 = 10_000,
    reply_bytes: u32 = 65_536,
    inbox_bytes: u32 = 16_777_216,
    metadata_bytes: u32 = 16_777_216,
    sessions: u32 = 1_024,
    routes: u32 = 100_000,
    receipts: u32 = 10_000,
    upload_buffer_bytes: u32 = 65_536,
});

// All scalar budgets are positive and finite; field names remain static in errors.
macro_rules! bounds {
    ($config:ident.$section:ident, $($field:ident: $max:expr),+ $(,)?) => {
        $(require($config.$section.$field > 0 && $config.$section.$field <= $max,
            concat!(stringify!($section), ".", stringify!($field)))?;)+
    };
}

impl Config {
    /// Read a bounded TOML file. HOME is used only for an initial `~/` component.
    pub fn load(path: &Path) -> Result<Self, AppError> {
        let mut input = String::new();
        let file = File::open(path).map_err(|_| AppError::ConfigRead)?;
        file.take(CONFIG_BYTES as u64 + 1)
            .read_to_string(&mut input)
            .map_err(|_| AppError::ConfigRead)?;
        let home = std::env::var_os("HOME").map(PathBuf::from);
        let config = Self::parse(&input, home.as_deref())?;
        if let Some(root) = &config.telegram.local_bot_api_files_root {
            let mountinfo = fs::read("/proc/self/mountinfo")
                .map_err(|_| AppError::InvalidConfig(LOCAL_BOT_API_FILES_ROOT))?;
            config.validate_local_path_aliases(root, &mountinfo)?;
        }
        Ok(config)
    }

    /// Parse and validate without filesystem mutations, environment changes or network I/O.
    pub fn parse(input: &str, home: Option<&Path>) -> Result<Self, AppError> {
        require(input.len() <= CONFIG_BYTES, "document size")?;
        let mut config: Self =
            toml::from_str(input).map_err(|_| AppError::InvalidConfig("TOML document"))?;
        config.validate(home)?;
        Ok(config)
    }

    fn validate(&mut self, home: Option<&Path>) -> Result<(), AppError> {
        require(
            self.server.listen.ip().is_loopback() && self.server.listen.port() != 0,
            "server.listen",
        )?;
        validate_source(
            &self.server.auth_token_env,
            &self.server.auth_token_file,
            "server.auth_token",
        )?;
        validate_source(
            &self.telegram.bot_token_env,
            &self.telegram.bot_token_file,
            "telegram.bot_token",
        )?;
        self.history
            .validate(&self.storage, &self.limits, self.server.authenticated())?;
        require(
            !self.server.delegation_enabled() || self.server.authenticated(),
            "server.delegation_token_file requires server.auth_token",
        )?;
        require(
            !self.server.create_auth_token_file || self.server.auth_token_file.is_some(),
            "server.create_auth_token_file",
        )?;
        let t = &self.telegram;
        const MAX_ID: u64 = (1 << 52) - 1;
        require(
            t.chat_id != 0
                && t.chat_id.unsigned_abs() <= MAX_ID
                && t.allowed_chat_ids.contains(&t.chat_id),
            "telegram.chat_id",
        )?;
        require(
            !t.allowed_chat_ids.is_empty()
                && t.allowed_chat_ids.len() <= 256
                && t.allowed_chat_ids
                    .iter()
                    .all(|id| *id != 0 && id.unsigned_abs() <= MAX_ID),
            "telegram.allowed_chat_ids",
        )?;
        require(
            !t.allowed_user_ids.is_empty()
                && t.allowed_user_ids.len() <= 256
                && t.allowed_user_ids.iter().all(|id| *id > 0 && *id <= MAX_ID),
            "telegram.allowed_user_ids",
        )?;
        bounds!(self.telegram, long_poll_timeout_seconds: 50);
        bounds!(self.delivery, wait_timeout_seconds: 86_400,
            processing_start_grace_seconds: 86_400, claim_lease_seconds: 600);
        bounds!(self.activity, typing_refresh_seconds: 5, typing_max_duration_seconds: 600);
        bounds!(self.storage, session_ttl_days: 3_650, route_ttl_days: 3_650,
            reply_ttl_days: 3_650, cleanup_interval_hours: 168);
        bounds!(self.files, max_outbound_mb: 50);
        require(
            self.activity.typing_refresh_seconds <= self.activity.typing_max_duration_seconds,
            "activity.typing_refresh_seconds",
        )?;
        let l = &self.limits;
        bounds!(self.limits, request_bytes: 1_048_576, telegram_response_bytes: 16_777_216,
            concurrent_requests: 1_024, background_tasks: 1_024, waiters: l.concurrent_requests,
            subscriptions: 1_024, subscription_queue: 1_024, inbox_items: 1_000_000,
            reply_bytes: l.telegram_response_bytes.min(l.inbox_bytes), inbox_bytes: 1_073_741_824,
            metadata_bytes: 1_073_741_824, sessions: 100_000, routes: 1_000_000,
            receipts: 1_000_000, upload_buffer_bytes: 65_536);
        require(
            (1_048_576..=1_073_741_824).contains(&self.storage.max_database_bytes)
                && u64::from(l.inbox_bytes) + u64::from(l.metadata_bytes)
                    < u64::from(self.storage.max_database_bytes),
            "storage.max_database_bytes",
        )?;
        self.storage.path = expand_path(&self.storage.path, home)?;
        require(self.storage.path.file_name().is_some(), "storage.path")?;
        for path in [
            &mut self.server.auth_token_file,
            &mut self.server.delegation_token_file,
            &mut self.telegram.bot_token_file,
        ]
        .into_iter()
        .flatten()
        {
            *path = expand_path(path, home)?;
            require(path.file_name().is_some(), "secret file path")?;
        }
        require(
            !self.files.allowed_roots.is_empty() && self.files.allowed_roots.len() <= 64,
            "files.allowed_roots",
        )?;
        for path in &mut self.files.allowed_roots {
            *path = expand_path(path, home)?;
            require(path.parent().is_some(), "files.allowed_roots")?;
        }
        if let Some(path) = &self.server.delegation_token_file {
            require(
                Some(path) != self.server.auth_token_file.as_ref()
                    && Some(path) != self.telegram.bot_token_file.as_ref()
                    && !self
                        .files
                        .allowed_roots
                        .iter()
                        .any(|root| path.starts_with(root)),
                "server.delegation_token_file separation",
            )?;
        }
        let secrets = [
            self.server.auth_token_file.as_deref(),
            self.server.delegation_token_file.as_deref(),
            self.telegram.bot_token_file.as_deref(),
        ];
        self.telegram.local_bot_api_address()?;
        self.downloads.normalize(
            home,
            self.telegram.bot_api,
            &self.files,
            &self.storage,
            secrets,
        )?;
        if let Some(root) = &mut self.telegram.local_bot_api_files_root {
            *root = expand_path(root, home)
                .map_err(|_| AppError::InvalidConfig(LOCAL_BOT_API_FILES_ROOT))?;
        }
        if let Some(root) = &self.telegram.local_bot_api_files_root {
            require(
                root.parent().is_some()
                    && !self.relay_paths().any(|path| paths_overlap(root, path)),
                LOCAL_BOT_API_FILES_ROOT,
            )?;
        }
        Ok(())
    }

    fn relay_paths(&self) -> impl Iterator<Item = &Path> {
        self.downloads
            .roots
            .iter()
            .chain(&self.files.allowed_roots)
            .map(PathBuf::as_path)
            .chain(std::iter::once(self.storage.path.as_path()))
            .chain(self.server.auth_token_file.as_deref())
            .chain(self.server.delegation_token_file.as_deref())
            .chain(self.telegram.bot_token_file.as_deref())
    }

    fn validate_local_path_aliases(&self, root: &Path, mountinfo: &[u8]) -> Result<(), AppError> {
        let root = resolve_existing_prefix(root)
            .map_err(|_| AppError::InvalidConfig(LOCAL_BOT_API_FILES_ROOT))?;
        match fs::symlink_metadata(&root) {
            Ok(metadata) => require(metadata.is_dir(), LOCAL_BOT_API_FILES_ROOT)?,
            Err(error) if error.kind() == io::ErrorKind::NotFound => (),
            Err(_) => return Err(AppError::InvalidConfig(LOCAL_BOT_API_FILES_ROOT)),
        }
        validate_path_separation(
            &root,
            self.relay_paths(),
            mountinfo,
            LOCAL_BOT_API_FILES_ROOT,
        )
    }

    fn validate_delegation_token_location(&self, path: &Path) -> Result<(), AppError> {
        let invalid = |_| AppError::InvalidConfig(DELEGATION_TOKEN_FILE);
        let path = resolve_existing_prefix(path).map_err(invalid)?;
        let mountinfo = fs::read("/proc/self/mountinfo").map_err(invalid)?;
        validate_path_separation(
            &path,
            self.files.allowed_roots.iter().map(PathBuf::as_path),
            &mountinfo,
            DELEGATION_TOKEN_FILE,
        )
    }
}

fn validate_path_separation<'a>(
    scope: &Path,
    paths: impl IntoIterator<Item = &'a Path>,
    mountinfo: &[u8],
    field: &'static str,
) -> Result<(), AppError> {
    let invalid = |_| AppError::InvalidConfig(field);
    let resolve = |path: &Path| resolve_existing_prefix(path).map_err(invalid);
    let scope_prefixes = existing_path_prefixes(scope).map_err(invalid)?;
    let mounts = mounts::MountTable::parse(mountinfo).ok_or(AppError::InvalidConfig(field))?;
    let backing_paths = |path: &Path| {
        mounts
            .backing_paths(path)
            .ok_or(AppError::InvalidConfig(field))
    };
    let scope_backing = backing_paths(scope)?;
    for path in paths {
        let path = resolve(path)?;
        require(!paths_overlap(scope, &path), field)?;
        let aliases = existing_path_prefixes(&path)
            .map_err(invalid)?
            .iter()
            .any(|prefix| scope_prefixes.iter().any(|scope| scope.overlaps(prefix)));
        require(!aliases, field)?;
        require(
            !backing_paths(&path)?
                .iter()
                .any(|path| scope_backing.iter().any(|scope| scope.overlaps(path))),
            field,
        )?;
    }
    Ok(())
}

fn require(valid: bool, field: &'static str) -> Result<(), AppError> {
    if valid {
        Ok(())
    } else {
        Err(AppError::InvalidConfig(field))
    }
}

fn validate_source(
    env: &Option<String>,
    file: &Option<PathBuf>,
    field: &'static str,
) -> Result<(), AppError> {
    require(env.is_none() || file.is_none(), field)?;
    if let Some(name) = env {
        let valid = name
            .bytes()
            .enumerate()
            .all(|(i, b)| b == b'_' || b.is_ascii_alphabetic() || (i > 0 && b.is_ascii_digit()));
        require(!name.is_empty() && valid, field)?;
    }
    Ok(())
}

fn expand_path(path: &Path, home: Option<&Path>) -> Result<PathBuf, AppError> {
    let expanded = if path.starts_with("~") {
        home.ok_or(AppError::InvalidConfig("HOME"))?.join(
            path.strip_prefix("~")
                .map_err(|_| AppError::InvalidConfig("path"))?,
        )
    } else {
        path.to_path_buf()
    };
    require(
        expanded.is_absolute()
            && !expanded
                .components()
                .any(|c| matches!(c, Component::ParentDir | Component::CurDir))
            && !expanded.as_os_str().as_encoded_bytes().contains(&0),
        "path",
    )?;
    Ok(expanded)
}

fn paths_overlap(left: &Path, right: &Path) -> bool {
    left.starts_with(right) || right.starts_with(left)
}

// Resolve aliases even where Relay will create the database or a secret later.
fn resolve_existing_prefix(path: &Path) -> io::Result<PathBuf> {
    for prefix in path.ancestors() {
        match prefix.canonicalize() {
            Ok(resolved) => {
                let remainder = path.strip_prefix(prefix).map_err(io::Error::other)?;
                return Ok(if remainder.as_os_str().is_empty() {
                    resolved
                } else {
                    resolved.join(remainder)
                });
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                // Trim trailing separators and dots so metadata does not follow a symlink.
                let prefix = prefix.components().as_path();
                // An unresolved symlink can redirect the missing suffix when its target appears.
                match prefix.symlink_metadata() {
                    Err(missing) if missing.kind() == io::ErrorKind::NotFound => (),
                    Err(other) => return Err(other),
                    Ok(_) => return Err(error),
                }
            }
            Err(error) => return Err(error),
        }
    }
    Err(io::ErrorKind::NotFound.into())
}

struct ExistingPathPrefix<'a> {
    device: u64,
    inode: u64,
    remainder: &'a Path,
}

impl ExistingPathPrefix<'_> {
    fn overlaps(&self, other: &Self) -> bool {
        self.device == other.device
            && self.inode == other.inode
            && paths_overlap(self.remainder, other.remainder)
    }
}

// Bind mounts can expose the same prefix under different canonical pathnames.
fn existing_path_prefixes(path: &Path) -> io::Result<Vec<ExistingPathPrefix<'_>>> {
    let mut prefixes = Vec::new();
    for ancestor in path.ancestors() {
        match fs::metadata(ancestor) {
            Ok(metadata) => prefixes.push(ExistingPathPrefix {
                device: metadata.dev(),
                inode: metadata.ino(),
                remainder: path.strip_prefix(ancestor).map_err(io::Error::other)?,
            }),
            Err(error) if error.kind() == io::ErrorKind::NotFound => (),
            Err(error) => return Err(error),
        }
    }
    Ok(prefixes)
}

#[cfg(test)]
mod tests;
