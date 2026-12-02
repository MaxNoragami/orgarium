//! Async-signal-safe termination listener for SIGTERM, SIGINT, and SIGHUP.
use std::io;

/// Delivers termination signal notifications on `rx` and cleans up handlers on drop.
pub struct SignalListener {
    pub rx: async_channel::Receiver<()>,
    #[cfg(unix)]
    _inner: unix::Inner,
}

impl SignalListener {
    /// Register handlers for `SIGTERM`, `SIGINT`, and `SIGHUP` on Unix (no-op receiver elsewhere).
    pub fn register() -> io::Result<Self> {
        #[cfg(unix)]
        {
            let (rx, _inner) = unix::register()?;
            Ok(Self { rx, _inner })
        }
        #[cfg(not(unix))]
        {
            let (_tx, rx) = async_channel::bounded(1);
            Ok(Self { rx })
        }
    }
}

#[cfg(unix)]
mod unix {
    use signal_hook_registry::SigId;
    use std::io;
    use std::os::fd::RawFd;
    use std::thread::JoinHandle;

    pub(super) struct Inner {
        ids: Vec<SigId>,
        write_fd: RawFd,
        thread: Option<JoinHandle<()>>,
    }

    impl Drop for Inner {
        fn drop(&mut self) {
            for id in self.ids.drain(..) {
                signal_hook_registry::unregister(id);
            }
            unsafe {
                libc::close(self.write_fd);
            }
            if let Some(t) = self.thread.take() {
                let _ = t.join();
            }
        }
    }

    pub(super) fn register() -> io::Result<(async_channel::Receiver<()>, Inner)> {
        let mut fds = [0 as RawFd; 2];
        if unsafe { libc::pipe(fds.as_mut_ptr()) } != 0 {
            return Err(io::Error::last_os_error());
        }
        let (read_fd, write_fd) = (fds[0], fds[1]);
        for fd in [read_fd, write_fd] {
            unsafe {
                libc::fcntl(fd, libc::F_SETFD, libc::FD_CLOEXEC);
            }
        }
        unsafe {
            let flags = libc::fcntl(write_fd, libc::F_GETFL);
            libc::fcntl(write_fd, libc::F_SETFL, flags | libc::O_NONBLOCK);
        }

        let mut ids = Vec::with_capacity(3);
        for sig in [libc::SIGTERM, libc::SIGINT, libc::SIGHUP] {
            let res = unsafe {
                signal_hook_registry::register(sig, move || {
                    let b = [1u8];
                    let _ = libc::write(write_fd, b.as_ptr().cast(), 1);
                })
            };
            match res {
                Ok(id) => ids.push(id),
                Err(e) => {
                    for id in ids {
                        signal_hook_registry::unregister(id);
                    }
                    unsafe {
                        libc::close(read_fd);
                        libc::close(write_fd);
                    }
                    return Err(e);
                }
            }
        }

        let (tx, rx) = async_channel::bounded(4);
        let thread = std::thread::Builder::new()
            .name("orgarium-signals".into())
            .spawn(move || {
                let mut buf = [0u8; 16];
                loop {
                    let n = unsafe { libc::read(read_fd, buf.as_mut_ptr().cast(), buf.len()) };
                    if n > 0 {
                        let _ = tx.try_send(());
                    } else if n == 0 {
                        break;
                    } else if io::Error::last_os_error().kind() != io::ErrorKind::Interrupted {
                        break;
                    }
                }
                unsafe {
                    libc::close(read_fd);
                }
            })?;

        Ok((
            rx,
            Inner {
                ids,
                write_fd,
                thread: Some(thread),
            },
        ))
    }
}
