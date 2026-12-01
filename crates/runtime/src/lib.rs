//! Runtime primitives: resolved paths, off-thread file I/O, document leases, serialized per-note saving, background indexing, folder watching, and single-instance hand-off.
mod cancel;
mod indexer;
mod instance;
mod io;
mod lease;
mod path;
mod session;
mod store;
mod watcher;

pub use cancel::{CancelFlag, CancelGuard};
pub use indexer::{INDEX_BATCH_SIZE, IndexEvent, NotebookIndex};
pub use instance::{InstanceGuard, InstanceRole, SingleInstance};
pub use io::{
    ContentHash, GateController, IoPool, WriteCheck, WriterGate, atomic_write, compare_and_write,
    hash_bytes, read_existing, read_note,
};
pub use lease::{FlushItem, Lease, LeaveError, SaveError, SaveStatus, StoreEvent};
pub use path::CanonicalPath;
pub use session::{SessionEntry, default_session_path, load_session, save_session};
pub use store::{AUTOSAVE_DELAY, DocumentStore};
pub use watcher::{
    FolderWatcher, RawWatchEvent, WATCH_DEBOUNCE, WatchEvent, is_relevant_org, start_raw_watcher,
};
