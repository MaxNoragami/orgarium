//! Cooperative cancellation flag for inner synchronous loops.
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// Shared cancellation signal checked between steps of background loops.
#[derive(Clone, Default, Debug)]
pub struct CancelFlag(Arc<AtomicBool>);

impl CancelFlag {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn cancel(&self) {
        self.0.store(true, Ordering::Release);
    }

    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::Acquire)
    }
}

/// Flips its [`CancelFlag`] when dropped, tying inner loops to a GPUI `Task`'s lifetime.
pub struct CancelGuard(CancelFlag);

impl CancelGuard {
    pub fn new() -> (Self, CancelFlag) {
        let flag = CancelFlag::new();
        (Self(flag.clone()), flag)
    }
}

impl Drop for CancelGuard {
    fn drop(&mut self) {
        self.0.cancel();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cancel_guard_flips_flag_when_dropped() {
        let (guard, flag) = CancelGuard::new();
        assert!(!flag.is_cancelled());
        drop(guard);
        assert!(flag.is_cancelled());
    }
}
