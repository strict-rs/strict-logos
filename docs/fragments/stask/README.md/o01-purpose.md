# stask

This crate is the consumer-compiled repository-specific extension seam. It exposes only the guarded `x` router; every standard repository workflow is provided by the installed `template` binary and reached through the root `justfile`.

`template-stask` tests the shared runner. The tests in this crate cover the registry and the commands it registers.
