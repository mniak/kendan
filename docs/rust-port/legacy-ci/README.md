# Retired build automation

These definitions are retained only for outstanding packaging requirements recorded
in [the legacy audit](../../../LEGACY-AUDIT.md). They were moved out of GitHub's workflow
directory and the default root AppVeyor configuration path so source pruning does
not trigger legacy builds or distribution. Their contents are unchanged from
`e71d5ed161fd9d1546688f9cfacc8811e1429841`.

The active workflow is [`.github/workflows/rust-port.yml`](../../../.github/workflows/rust-port.yml),
which runs the root Cargo workspace. See the [README](../../../README.md) for current
build instructions. Do not execute these
reference definitions against the deliberately incomplete C++ source corpus.
An externally configured AppVeyor project that selects a custom configuration path
must be disabled separately in that service; this repository change cannot alter
external project settings.
