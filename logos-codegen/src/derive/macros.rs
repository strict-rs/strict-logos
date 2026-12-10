//! Output of the `debug` feature.

use core::fmt;
use std::io;
use std::io::Write as _;

/// Debug messages written to standard error when the `debug` feature is enabled.
///
/// The first failed write is kept so that it can be reported as a derive diagnostic.
#[derive(Debug, Default)]
pub(super) struct DebugLog {
  /// First failure to write a message.
  failure: Option<io::Error>,
}

impl DebugLog {
  /// Write `message`, prefixed with the source location that logged it, when the `debug` feature
  /// is enabled.
  pub(super) fn line(&mut self, file: &str, line: u32, message: fmt::Arguments<'_>) {
    if !cfg!(feature = "debug") || self.failure.is_some() {
      return;
    }
    if let Err(failure) = writeln!(io::stderr().lock(), "[{file}:{line}] {message}") {
      self.failure = Some(failure);
    }
  }

  /// The first failure to write a message, if any.
  pub(super) fn into_failure(self) -> Option<io::Error> {
    self.failure
  }
}

/// Write a formatted message to a [`DebugLog`] with the location of the call.
macro_rules! debug {
    ($log:expr, $($arg:tt)*) => {
        $log.line(file!(), line!(), format_args!($($arg)*))
    }
}
