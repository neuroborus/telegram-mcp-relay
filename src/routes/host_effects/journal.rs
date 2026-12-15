//! Private journal and the disposable workspace's instrumented executor.

use super::*;
use aws_lc_rs::digest::{SHA256, digest};
use rustix::fs::{FlockOperation, flock};
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicUsize, Ordering};

const BEFORE: &[u8] = b"Draft answer\n";
const AFTER: &[u8] = b"Approved answer\n";
pub(super) const TARGET: &str = "answer.txt";
pub(super) const EDIT_TEXT: &str = "Save the approved answer in answer.txt.";
pub(super) const COMMIT_TEXT: &str = "Create a local commit for the approved answer.";
const SUBJECT: &str = "Record the approved answer";

fn fingerprint(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    let mut hex = String::with_capacity(64);
    for byte in digest(&SHA256, bytes).as_ref() {
        write!(hex, "{byte:02x}").unwrap();
    }
    hex
}

#[derive(Serialize, Deserialize)]
pub(super) enum Effect {
    Edit {
        target: String,
        before: String,
        after: String,
    },
    Commit {
        parent: String,
        tree: String,
        subject: String,
    },
}

impl Effect {
    pub(super) fn action(&self) -> &'static str {
        match self {
            Self::Edit { .. } => "edit_files",
            Self::Commit { .. } => "local_commit",
        }
    }

    fn fingerprint(&self) -> String {
        fingerprint(&serde_json::to_vec(self).unwrap())
    }
}

#[derive(Serialize, Deserialize)]
struct Commit {
    id: String,
    parent: String,
    tree: String,
    subject: String,
}

#[derive(Serialize, Deserialize)]
pub(super) struct Intent {
    pub(super) effect: Effect,
    pub(super) fingerprint: String,
    pub(super) completed: bool,
}

impl Intent {
    pub(super) fn new(effect: Effect) -> Self {
        Self {
            fingerprint: effect.fingerprint(),
            effect,
            completed: false,
        }
    }
}

pub(super) struct LockedAction {
    _lock: fs::File,
    path: PathBuf,
}

impl LockedAction {
    pub(super) fn ticket(&self, claim: &Value, intent: &Intent) -> Admission {
        assert_eq!(
            self.path.file_stem().unwrap(),
            action_key(claim, intent.effect.action()).as_str()
        );
        Admission {
            journal_path: self.path.clone(),
            fingerprint: intent.fingerprint.clone(),
        }
    }

    pub(super) fn load(&self) -> Option<Intent> {
        match fs::read(&self.path) {
            Ok(bytes) => {
                let intent: Intent = serde_json::from_slice(&bytes).unwrap();
                assert_eq!(intent.fingerprint, intent.effect.fingerprint());
                Some(intent)
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
            Err(error) => panic!("Could not read the fixture intent: {error}"),
        }
    }

    pub(super) fn save(&self, intent: &Intent) {
        save_private(&self.path, intent);
    }
}

fn action_key(claim: &Value, action: &str) -> String {
    let scope = json!([claim["session_key"], claim["reply_id"], action]);
    fingerprint(scope.to_string().as_bytes())
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Observed {
    Before,
    After,
    Uncertain,
}

#[derive(Clone)]
pub(super) struct Workspace {
    root: PathBuf,
    journal: PathBuf,
    dispatches: Arc<AtomicUsize>,
}

impl Workspace {
    pub(super) fn new(directory: &Path) -> Self {
        let root = directory.join("workspace");
        let journal = directory.join("intents");
        for path in [&root, &journal] {
            fs::DirBuilder::new().mode(0o700).create(path).unwrap();
        }
        write_private(&root.join(TARGET), BEFORE);
        save_private(
            &root.join("head.json"),
            &Commit {
                id: "synthetic-base".into(),
                parent: String::new(),
                tree: fingerprint(BEFORE),
                subject: "Fixture base".into(),
            },
        );
        Self {
            root,
            journal,
            dispatches: Arc::default(),
        }
    }

    pub(super) fn try_lock(&self, claim: &Value, action: &str) -> Option<LockedAction> {
        let stem = self.journal.join(action_key(claim, action));
        let lock = fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .mode(0o600)
            .open(stem.with_extension("lock"))
            .unwrap();
        match flock(&lock, FlockOperation::NonBlockingLockExclusive) {
            Ok(()) => Some(LockedAction {
                _lock: lock,
                path: stem.with_extension("json"),
            }),
            Err(rustix::io::Errno::WOULDBLOCK) => None,
            Err(error) => panic!("Could not lock the fixture intent: {error}"),
        }
    }

    pub(super) fn save_claim(&self, claim: &Value) -> PathBuf {
        let key = json!([claim["session_key"], claim["reply_id"]]);
        let path = self.journal.join(format!(
            "claim-{}.json",
            fingerprint(key.to_string().as_bytes())
        ));
        save_private(&path, claim);
        path
    }

    pub(super) fn load_claim(path: &Path) -> Value {
        serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
    }

    // Only the two literal requests understood by this fixture represent a host approval.
    pub(super) fn approve(&self, preview: &Value, target: &str) -> Option<Effect> {
        if preview["workspace_id"] != WORKSPACE || target != TARGET {
            return None;
        }
        match (preview["action"].as_str(), preview["text"].as_str()) {
            (Some("edit_files"), Some(EDIT_TEXT)) => Some(Effect::Edit {
                target: target.into(),
                before: self.tree(),
                after: fingerprint(AFTER),
            }),
            (Some("local_commit"), Some(COMMIT_TEXT)) => Some(Effect::Commit {
                parent: self.head().id,
                tree: self.tree(),
                subject: SUBJECT.into(),
            }),
            _ => None,
        }
    }

    fn tree(&self) -> String {
        fingerprint(&fs::read(self.root.join(TARGET)).unwrap())
    }

    fn head(&self) -> Commit {
        serde_json::from_slice(&fs::read(self.root.join("head.json")).unwrap()).unwrap()
    }

    pub(super) fn observe(&self, intent: &Intent) -> Observed {
        match &intent.effect {
            Effect::Edit {
                target,
                before,
                after,
            } => {
                assert_eq!(target, TARGET);
                let current = self.tree();
                if current == *after {
                    Observed::After
                } else if current == *before {
                    Observed::Before
                } else {
                    Observed::Uncertain
                }
            }
            Effect::Commit {
                parent,
                tree,
                subject,
            } => {
                let head = self.head();
                if head.id == intent.fingerprint
                    && head.parent == *parent
                    && head.tree == *tree
                    && head.subject == *subject
                {
                    Observed::After
                } else if head.id == *parent && self.tree() == *tree {
                    Observed::Before
                } else {
                    Observed::Uncertain
                }
            }
        }
    }

    pub(super) fn dispatch(&self, lock: &LockedAction, admission: Admission) {
        let intent = lock.load().unwrap();
        assert_eq!(lock.path, admission.journal_path);
        assert_eq!(intent.fingerprint, admission.fingerprint);
        assert!(!intent.completed);
        assert_eq!(self.observe(&intent), Observed::Before);
        self.dispatches.fetch_add(1, Ordering::Relaxed);
        match &intent.effect {
            Effect::Edit { target, .. } => write_private(&self.root.join(target), AFTER),
            Effect::Commit {
                parent,
                tree,
                subject,
            } => save_private(
                &self.root.join("head.json"),
                &Commit {
                    id: intent.fingerprint,
                    parent: parent.clone(),
                    tree: tree.clone(),
                    subject: subject.clone(),
                },
            ),
        }
    }

    pub(super) fn change_file(&self, bytes: &[u8]) {
        write_private(&self.root.join(TARGET), bytes);
    }

    pub(super) fn dispatches(&self) -> usize {
        self.dispatches.load(Ordering::Relaxed)
    }

    pub(super) fn recover(&self, lock: &LockedAction) -> Observed {
        let mut intent = lock.load().unwrap();
        let observed = self.observe(&intent);
        if observed == Observed::After {
            intent.completed = true;
            lock.save(&intent);
        } else if intent.completed {
            return Observed::Uncertain;
        }
        observed
    }
}
