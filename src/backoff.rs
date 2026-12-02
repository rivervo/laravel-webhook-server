//! How long to wait between attempts: `BackoffStrategy`.

use std::fmt;

/// Decides how many seconds to wait before the next attempt: `BackoffStrategy`.
pub trait BackoffStrategy: fmt::Debug + Send + Sync + 'static {
    /// The seconds to wait after the `attempt`th attempt failed, starting at 1:
    /// `waitInSecondsAfterAttempt`.
    fn wait_in_seconds_after_attempt(&self, attempt: u32) -> u64;
}

/// Waits 10, 100, 1,000 and 10,000 seconds after the first four attempts, and 100,000 seconds
/// after later ones: `ExponentialBackoffStrategy`.
#[derive(Debug, Clone, Copy, Default)]
pub struct ExponentialBackoffStrategy;

impl BackoffStrategy for ExponentialBackoffStrategy {
    fn wait_in_seconds_after_attempt(&self, attempt: u32) -> u64 {
        if attempt > 4 {
            return 100_000;
        }

        10_u64.pow(attempt)
    }
}
