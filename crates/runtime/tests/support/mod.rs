//! Test-only deterministic I/O pause hook at pre-I/O and post-commit result-delivery boundaries.
use gpui::BackgroundExecutor;
use std::cell::RefCell;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

struct Hook {
    after_commit: bool,
    started: async_channel::Sender<()>,
    release: async_channel::Receiver<()>,
    count: AtomicUsize,
}

thread_local! {
    static HOOK: RefCell<Option<Arc<Hook>>> = const { RefCell::new(None) };
}

/// Scoped test guard pausing `io::unblock` calls on the current test thread until released.
pub struct IoPause {
    started: async_channel::Receiver<()>,
    release: async_channel::Sender<()>,
    hook: Arc<Hook>,
}

impl IoPause {
    /// Pause each off-thread I/O call right before its filesystem work runs.
    pub fn before() -> Self {
        Self::install(false)
    }

    /// Pause each off-thread I/O call after its filesystem commit finishes, before result delivery.
    pub fn after_commit() -> Self {
        Self::install(true)
    }

    fn install(after_commit: bool) -> Self {
        let ((started_tx, started), (release, release_rx)) =
            (async_channel::unbounded(), async_channel::unbounded());
        let hook = Arc::new(Hook {
            after_commit,
            started: started_tx,
            release: release_rx,
            count: AtomicUsize::new(0),
        });
        HOOK.with(|h| *h.borrow_mut() = Some(Arc::clone(&hook)));
        Self {
            started,
            release,
            hook,
        }
    }

    /// Stop pausing newly spawned I/O calls while keeping already-paused calls held.
    pub fn disarm(&self) {
        HOOK.with(|h| *h.borrow_mut() = None);
    }

    pub fn try_take_started(&self) -> bool {
        self.started.try_recv().is_ok()
    }

    pub fn release(&self) {
        let _ = self.release.try_send(());
    }

    pub fn count(&self) -> usize {
        self.hook.count.load(Ordering::Acquire)
    }
}

impl Drop for IoPause {
    fn drop(&mut self) {
        self.disarm();
        for _ in 0..self.count() {
            let _ = self.release.try_send(());
        }
    }
}

async fn wait_at(hook: Option<&Arc<Hook>>, after_commit: bool) {
    if let Some(h) = hook.filter(|h| h.after_commit == after_commit) {
        h.count.fetch_add(1, Ordering::AcqRel);
        let _ = h.started.send(()).await;
        let _ = h.release.recv().await;
    }
}

pub(crate) async fn run_io<T: Send + 'static>(
    bg: &BackgroundExecutor,
    f: impl FnOnce() -> T + Send + 'static,
) -> T {
    let hook = HOOK.with(|h| h.borrow().clone());
    wait_at(hook.as_ref(), false).await;
    let res = bg.spawn(async move { f() }).await;
    wait_at(hook.as_ref(), true).await;
    res
}

/// Asks the running app to show itself without reading the reply. On Windows the server's end of the pipe
/// then stays open until the reply is read, or until this process exits.
pub fn unread_request(dir: &std::path::Path) -> interprocess::local_socket::Stream {
    use interprocess::local_socket::prelude::*;
    use std::io::Write;
    let (name, _) = crate::instance::socket_name(dir).unwrap();
    let mut stream = interprocess::local_socket::Stream::connect(name).unwrap();
    stream.write_all(b"open\n").unwrap();
    stream
}

pub fn read_reply(mut stream: interprocess::local_socket::Stream) -> String {
    use std::io::Read;
    let mut reply = [0u8; 3];
    stream.read_exact(&mut reply).unwrap();
    String::from_utf8_lossy(&reply).into_owned()
}
