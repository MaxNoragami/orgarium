/// SIGINT and SIGTERM reach a listener moved into another thread's task. SIGHUP neither kills the process nor reaches it.
#[cfg(unix)]
#[test]
fn quit_signals_reach_a_moved_listener_and_sighup_is_dropped() {
    use futures::executor::block_on;
    use runtime::{QuitSignal, QuitSignals};

    let mut signals = QuitSignals::listen().unwrap();
    let task = std::thread::spawn(move || {
        block_on(async move { [signals.recv().await, signals.recv().await] })
    });
    for sig in [libc::SIGHUP, libc::SIGINT, libc::SIGHUP, libc::SIGTERM] {
        assert_eq!(unsafe { libc::raise(sig) }, 0);
    }
    assert_eq!(
        task.join().unwrap(),
        [Some(QuitSignal::Interrupt), Some(QuitSignal::Terminate)]
    );
}
