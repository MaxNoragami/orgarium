#[cfg(unix)]
#[test]
fn sigterm_sigint_and_sighup_deliver_quit_notifications() {
    use runtime::SignalListener;
    use std::time::{Duration, Instant};

    let listener = SignalListener::register().unwrap();
    for sig in [libc::SIGHUP, libc::SIGINT, libc::SIGTERM] {
        assert_eq!(unsafe { libc::raise(sig) }, 0);
        let deadline = Instant::now() + Duration::from_secs(2);
        let mut got = false;
        while Instant::now() < deadline {
            if listener.rx.try_recv().is_ok() {
                got = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(got, "signal {sig} must notify listener");
    }
}
