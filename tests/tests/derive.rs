/// Checks valid derives and the compiler diagnostics for invalid definitions.
#[test]
fn test_derive() -> Result<(), trybuild::TryBuildError> {
  let mut cases = trybuild::TestCases::new();
  cases.pass("tests/ui/ok/*.rs");
  cases.compile_fail("tests/ui/err/*.rs");
  cases.run()
}
