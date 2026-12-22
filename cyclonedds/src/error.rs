//! DDS error types and helpers.

#[cfg(feature = "std")]
use thiserror::Error;

#[cfg(feature = "std")]
#[derive(Debug, Error)]
pub enum DdsError {
    #[error("DDS error code: {0}")]
    ReturnCode(i32),

    #[error("invalid entity handle: {0}")]
    InvalidEntity(i32),

    #[error("out of resources")]
    OutOfResources,

    #[error("operation timed out")]
    Timeout,

    #[error("unsupported: {0}")]
    Unsupported(String),

    #[error("bad parameter: {0}")]
    BadParameter(String),

    #[error("precondition not met: {0}")]
    PreconditionNotMet(String),

    #[error("out of memory")]
    OutOfMemory,

    #[error("already deleted")]
    AlreadyDeleted,

    #[error("DDS: {0}")]
    Other(String),
}

#[cfg(all(feature = "no_std", not(feature = "std")))]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DdsError {
    ReturnCode(i32),
    InvalidEntity(i32),
    OutOfResources,
    Timeout,
    Unsupported(alloc::string::String),
    BadParameter(alloc::string::String),
    PreconditionNotMet(alloc::string::String),
    OutOfMemory,
    AlreadyDeleted,
    Other(alloc::string::String),
}

#[cfg(all(feature = "no_std", not(feature = "std")))]
impl core::fmt::Display for DdsError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            DdsError::ReturnCode(c) => write!(f, "DDS error code: {c}"),
            DdsError::InvalidEntity(c) => write!(f, "invalid entity handle: {c}"),
            DdsError::OutOfResources => write!(f, "out of resources"),
            DdsError::Timeout => write!(f, "operation timed out"),
            DdsError::Unsupported(s) => write!(f, "unsupported: {s}"),
            DdsError::BadParameter(s) => write!(f, "bad parameter: {s}"),
            DdsError::PreconditionNotMet(s) => write!(f, "precondition not met: {s}"),
            DdsError::OutOfMemory => write!(f, "out of memory"),
            DdsError::AlreadyDeleted => write!(f, "already deleted"),
            DdsError::Other(s) => write!(f, "DDS: {s}"),
        }
    }
}

#[cfg(all(feature = "no_std", not(feature = "std")))]
impl core::error::Error for DdsError {}

impl From<i32> for DdsError {
    fn from(code: i32) -> Self {
        // The table is `dds/ddsrt/retcode.h:32-45`. Two entries used to be off by
        // meaning rather than by value: `-2` is UNSUPPORTED, not out of memory,
        // and `-12` is ILLEGAL_OPERATION, not unsupported. Both mattered —
        // `is_transient()` used to answer `true` for `OutOfMemory`, so every
        // permanently unsupported operation looked worth retrying. CycloneDDS
        // has no out-of-memory retcode at all: `ddsrt_malloc` aborts rather than
        // returning null, which is also why the null checks around `dds_alloc`
        // are dead code.
        match code {
            0 => DdsError::Other("unexpected success-to-error conversion".into()),
            -1 => DdsError::ReturnCode(code),
            -2 => DdsError::Unsupported("feature unsupported".into()),
            -3 => DdsError::BadParameter("bad parameter".into()),
            -4 => DdsError::PreconditionNotMet("precondition not met".into()),
            -5 => DdsError::OutOfResources,
            -6 => DdsError::Other("not enabled".into()),
            -7 => DdsError::Unsupported("immutable policy".into()),
            -8 => DdsError::Unsupported("inconsistent policy".into()),
            -9 => DdsError::AlreadyDeleted,
            -10 => DdsError::Timeout,
            -11 => DdsError::Other("no data".into()),
            -12 => DdsError::Other("illegal operation".into()),
            -13 => DdsError::Other("not allowed by security".into()),
            _ => DdsError::ReturnCode(code),
        }
    }
}

pub type DdsResult<T> = Result<T, DdsError>;

impl DdsError {
    pub fn raw_code(&self) -> Option<i32> {
        match self {
            DdsError::ReturnCode(code) | DdsError::InvalidEntity(code) => Some(*code),
            DdsError::BadParameter(_) => Some(-3),
            DdsError::PreconditionNotMet(_) => Some(-4),
            DdsError::OutOfResources => Some(-5),
            DdsError::AlreadyDeleted => Some(-9),
            DdsError::Timeout => Some(-10),
            // `OutOfMemory` is raised by this crate, not by CycloneDDS — the
            // sequence constructors return it on a `len × size` overflow. It has
            // no retcode: -2 belongs to UNSUPPORTED. `Unsupported` covers several
            // codes (-2, -7, -8), so it has no single one either.
            DdsError::OutOfMemory | DdsError::Unsupported(_) | DdsError::Other(_) => None,
        }
    }

    /// Returns `true` when CycloneDDS reports a shortage that may clear and
    /// the operation may succeed on retry: a timeout or out of resources.
    ///
    /// The generic error, `ReturnCode(-1)`, is not one of them: the code says
    /// nothing about the cause, and the causes in `dds_write` mostly do not
    /// clear. Nor is [`DdsError::OutOfMemory`]: this crate returns it for a
    /// `len × size` overflow, which repeats.
    pub fn is_transient(&self) -> bool {
        matches!(self, DdsError::Timeout | DdsError::OutOfResources)
    }
}

#[cfg(feature = "native")]
pub fn err_nr(code: i32) -> i32 {
    cyclonedds_rust_sys::dds_err_nr(code)
}

#[cfg(feature = "native")]
pub fn err_line(code: i32) -> u32 {
    cyclonedds_rust_sys::dds_err_line(code)
}

#[cfg(feature = "native")]
pub fn err_file_id(code: i32) -> u32 {
    cyclonedds_rust_sys::dds_err_file_id(code)
}

#[cfg(feature = "native")]
pub fn check(ret: i32) -> DdsResult<()> {
    if ret >= 0 {
        Ok(())
    } else {
        Err(DdsError::from(ret))
    }
}

#[cfg(feature = "native")]
pub fn check_entity(ret: i32) -> DdsResult<i32> {
    if ret >= 0 {
        Ok(ret)
    } else {
        Err(DdsError::from(ret))
    }
}

/// Longest wait [`retry_while`] inserts between two attempts. A base delay
/// above it is kept as it is.
#[cfg(feature = "native")]
const MAX_BACKOFF: std::time::Duration = std::time::Duration::from_secs(1);

/// Runs `op` again while it fails with an error `retryable` accepts, at most
/// `max_retries` times, waiting `base_delay` before the first retry and
/// doubling the wait up to [`MAX_BACKOFF`].
///
/// Returns the first error `retryable` rejects, or the last one once the
/// retries are spent -- the error itself, never a stand-in for it.
#[cfg(feature = "native")]
pub(crate) fn retry_while<T>(
    max_retries: u32,
    base_delay: std::time::Duration,
    retryable: impl Fn(&DdsError) -> bool,
    mut op: impl FnMut() -> DdsResult<T>,
) -> DdsResult<T> {
    let cap = MAX_BACKOFF.max(base_delay);
    let mut delay = base_delay;
    let mut attempt = 0u32;
    loop {
        match op() {
            Ok(value) => return Ok(value),
            Err(err) if attempt < max_retries && retryable(&err) => {
                std::thread::sleep(delay);
                delay = next_delay(delay, cap);
                attempt += 1;
            }
            Err(err) => return Err(err),
        }
    }
}

/// The wait after one of `delay`: twice as long, at most `cap`. `Duration`
/// saturates instead of panicking on the overflow.
#[cfg(feature = "native")]
fn next_delay(delay: std::time::Duration, cap: std::time::Duration) -> std::time::Duration {
    delay.saturating_mul(2).min(cap)
}

#[cfg(feature = "native")]
#[cfg(test)]
mod tests {
    use super::{err_file_id, err_line, err_nr, next_delay, retry_while, DdsError, DdsResult};
    use std::cell::Cell;
    use std::time::Duration;

    #[test]
    fn public_error_helpers_match_current_c_header_macros() {
        assert_eq!(err_nr(-10), -10);
        assert_eq!(err_line(-10), 0);
        assert_eq!(err_file_id(-10), 0);
    }

    #[test]
    fn raw_code_exposes_structured_return_codes() {
        assert_eq!(DdsError::from(-10).raw_code(), Some(-10));
        assert_eq!(DdsError::from(-3).raw_code(), Some(-3));
        assert_eq!(DdsError::Unsupported("x".into()).raw_code(), None);
    }

    #[test]
    fn only_the_shortages_are_transient() {
        assert!(DdsError::Timeout.is_transient());
        assert!(DdsError::OutOfResources.is_transient());
        // The code says nothing about the cause, and in `dds_write` the
        // causes mostly do not clear.
        assert!(!DdsError::ReturnCode(-1).is_transient());
        // Returned for a `len × size` overflow, which repeats.
        assert!(!DdsError::OutOfMemory.is_transient());
        assert!(!DdsError::BadParameter("x".into()).is_transient());
        assert!(!DdsError::PreconditionNotMet("x".into()).is_transient());
        assert!(!DdsError::AlreadyDeleted.is_transient());
    }

    /// An operation that always fails with `fail(attempt)` and counts the
    /// attempts in `attempts`.
    fn always_failing<'a>(
        attempts: &'a Cell<usize>,
        fail: impl Fn(usize) -> DdsError + 'a,
    ) -> impl FnMut() -> DdsResult<u8> + 'a {
        move || {
            let attempt = attempts.get();
            attempts.set(attempt + 1);
            Err(fail(attempt))
        }
    }

    #[test]
    fn retry_stops_at_the_first_error_it_is_not_asked_to_retry() {
        let attempts = Cell::new(0);
        let op = always_failing(&attempts, |_| DdsError::BadParameter("x".into()));
        let err = retry_while(5, Duration::ZERO, DdsError::is_transient, op).unwrap_err();
        assert!(matches!(err, DdsError::BadParameter(_)));
        assert_eq!(attempts.get(), 1);
    }

    #[test]
    fn retry_returns_the_value_once_the_operation_succeeds() {
        let attempts = Cell::new(0);
        let value = retry_while(5, Duration::ZERO, DdsError::is_transient, || {
            let attempt = attempts.get();
            attempts.set(attempt + 1);
            match attempt {
                0 | 1 => Err(DdsError::Timeout),
                _ => Ok(7),
            }
        })
        .unwrap();
        assert_eq!(value, 7);
        assert_eq!(attempts.get(), 3);
    }

    #[test]
    fn retry_returns_the_last_error_itself() {
        let attempts = Cell::new(0);
        let op = always_failing(&attempts, |_| DdsError::OutOfResources);
        let err = retry_while(3, Duration::ZERO, DdsError::is_transient, op).unwrap_err();
        assert!(matches!(err, DdsError::OutOfResources));
        assert_eq!(attempts.get(), 4);
    }

    #[test]
    fn no_retries_leaves_a_single_attempt() {
        let attempts = Cell::new(0);
        let op = always_failing(&attempts, |_| DdsError::Timeout);
        let err = retry_while(0, Duration::ZERO, DdsError::is_transient, op).unwrap_err();
        assert!(matches!(err, DdsError::Timeout));
        assert_eq!(attempts.get(), 1);
    }

    #[test]
    fn retry_goes_by_the_predicate_not_by_is_transient_alone() {
        // Participant creation retries the generic error on top: `ddsi_init`
        // reports a failure to get the domain's sockets as `-1`.
        let attempts = Cell::new(0);
        let op = always_failing(&attempts, |_| DdsError::ReturnCode(-1));
        let err = retry_while(
            2,
            Duration::ZERO,
            |err| err.is_transient() || matches!(err, DdsError::ReturnCode(-1)),
            op,
        )
        .unwrap_err();
        assert!(matches!(err, DdsError::ReturnCode(-1)));
        assert_eq!(attempts.get(), 3);
    }

    #[test]
    fn backoff_doubles_up_to_the_cap() {
        let cap = Duration::from_millis(1_000);
        let mut delay = Duration::from_millis(1);
        let mut waits = Vec::new();
        for _ in 0..11 {
            waits.push(delay.as_millis());
            delay = next_delay(delay, cap);
        }
        assert_eq!(waits, vec![1, 2, 4, 8, 16, 32, 64, 128, 256, 512, 1000]);
    }

    #[test]
    fn backoff_saturates_instead_of_panicking() {
        // `delay *= 2` used to panic here, after enough doublings.
        let cap = Duration::from_secs(1);
        assert_eq!(next_delay(Duration::MAX, cap), cap);
        assert_eq!(next_delay(Duration::MAX, Duration::MAX), Duration::MAX);
    }
}
