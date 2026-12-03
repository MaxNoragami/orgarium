//! Signals that ask the app to quit, as one async stream on Unix and Windows.
use async_signal::{Signal, Signals};
use futures_lite::StreamExt;
use std::io;

/// A signal asking the app to quit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QuitSignal {
    /// SIGINT, or Ctrl-C in a Windows console.
    Interrupt,
    /// SIGTERM.
    Terminate,
}

impl QuitSignal {
    /// The conventional exit status of a process this signal stopped: 128 plus its number.
    pub fn exit_status(self) -> i32 {
        match self {
            Self::Interrupt => 130,
            Self::Terminate => 143,
        }
    }
}

/// Holds the handlers while the app listens. SIGHUP is caught and dropped, so the app outlives the terminal that started it.
pub struct QuitSignals(Signals);

impl QuitSignals {
    pub fn listen() -> io::Result<Self> {
        #[cfg(unix)]
        let set = [Signal::Int, Signal::Term, Signal::Hup];
        #[cfg(windows)]
        let set = [Signal::Int];
        Signals::new(set).map(Self)
    }

    /// The next quit signal, or `None` once the stream fails.
    pub async fn recv(&mut self) -> Option<QuitSignal> {
        loop {
            match self.0.next().await? {
                Ok(Signal::Int) => return Some(QuitSignal::Interrupt),
                Ok(Signal::Term) => return Some(QuitSignal::Terminate),
                Ok(_) => {}
                Err(_) => return None,
            }
        }
    }
}
