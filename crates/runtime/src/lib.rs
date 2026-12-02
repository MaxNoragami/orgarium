//! Runtime primitives: resolved paths, off-thread file I/O, per-note state machine, document store, unified notebook watcher/index, session persistence, and single-instance hand-off.
mod cancel;
mod indexer;
mod instance;
mod io;
mod note_state;
mod notebook;
mod path;
mod session;
mod signals;
mod store;
#[cfg(any(test, feature = "test-support"))]
pub mod test_support;
mod watcher;

pub use indexer::{INDEX_BATCH_SIZE, IndexEvent, NotebookIndex};
pub use instance::{InstanceGuard, InstanceRole, SingleInstance};
pub use io::{
    ContentHash, WriteCheck, atomic_write, compare_and_write, hash_bytes, read_existing, read_note,
    spawn_io, unblock,
};
pub use note_state::{
    DiskState, Effect, Input, IoOutcome, IoSlot, NoteState, Phase, SaveError, SaveMode,
};
pub use notebook::Notebook;
pub use path::{CanonicalPath, decode_path, encode_path};
pub use session::{SessionEntry, SessionWriter, default_session_path, load_session, save_session};
pub use signals::SignalListener;
pub use store::{AUTOSAVE_DELAY, DocumentStore, LeaveError, NoteReader, StoreEvent};
pub use watcher::{
    FolderWatcher, RawWatchEvent, WATCH_DEBOUNCE, WatchEvent, is_relevant_org, start_raw_watcher,
};
