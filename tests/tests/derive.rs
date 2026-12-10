//! Valid derives compile and run, and invalid definitions produce the recorded diagnostics.

#[cfg(test)]
mod tests {
  use trybuild::TestCases;
  use trybuild::TryBuildError;

  #[test]
  fn test_derive() -> Result<(), TryBuildError> {
    let mut cases = TestCases::new();
    cases.pass("tests/ui/ok/*.rs");
    cases.compile_fail("tests/ui/err/*.rs");
    cases.run()
  }
}
