use async_signal::{Signal, Signals};
use futures_lite::StreamExt;
use std::io;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QuitSignal {
    /// SIGINT, or Ctrl-C in a Windows console.
    Interrupt,
    Terminate,
}

impl QuitSignal {
    pub fn exit_status(self) -> i32 {
        match self {
            Self::Interrupt => 130,
            Self::Terminate => 143,
        }
    }
}

/// SIGHUP is caught and dropped, so the app outlives its terminal.
pub struct QuitSignals(Signals);

impl QuitSignals {
    pub fn listen() -> io::Result<Self> {
        #[cfg(unix)]
        let set = [Signal::Int, Signal::Term, Signal::Hup];
        #[cfg(windows)]
        let set = [Signal::Int];
        Signals::new(set).map(Self)
    }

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
