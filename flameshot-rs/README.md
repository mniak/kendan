# Flameshot Rust port

Implementation of the [Rust port plan](../docs/rust-port/PLAN.md). This workspace is
independent of the existing C++ build. It does not build, link to or launch Flameshot
or Qt.

## Development

Use Rust 1.95 or later (required by eframe 0.38.1). From this directory:

```sh
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all --check
```

The initial workspace contains pure geometry (`fs-core`), a configuration codec
(`fs-config`), an eframe editor preview (`fs-ui`) and the development entrypoint.

```sh
cargo run -p flameshot-rs -- --help
cargo run -p flameshot-rs -- config --check /path/to/flameshot.ini
cargo run -p flameshot-rs -- preview
cargo run -p flameshot-rs -- preview --config /path/to/flameshot.ini
```

`preview` explicitly opens a Rust GUI using a synthetic canvas. It does not capture
the screen. The development commands are not yet the upstream-compatible CLI.
The preview provides region selection, pencil, line, arrow, rectangle and ellipse
tools, colour/thickness controls and undo/redo. Configuration can initialise the
theme, drawing settings, dimming and undo limit through `preview --config`.
Tool controls use the original Flameshot SVG assets in circular buttons around the
selection. The gear button opens colour/thickness settings; tooltips show action names
and shortcuts. Tools appear after creating a selection.
Configuration checking is read-only and currently covers the implemented subset;
it is not a full conformance claim.

The codec preserves an unchanged file byte-for-byte and supports quoted strings,
lists, escapes, editor defaults and the legacy button-list blob from the example INI.
Edits use canonical ordering and do not preserve comments. Full Qt colour names,
shortcut parsing/default resolution, multiline continuations, filesystem validation
and native config-path discovery are not implemented yet. Unknown keys are retained.

The embedded toolbar assets come from `data/img/material/` in the parent repository;
their attribution and Apache-2.0 licence remain in that directory's `README.md` and
`LICENSE.txt`. Build this workspace within the repository so those assets are available.

The preview renderer is temporary egui drawing. The planned production renderer
uses tiny-skia; native capture, export, clipboard and platform integration follow
the phase gates in the plan. No installed Flameshot binary is used for validation.

## Parallel work

The integrator owns manifests, crate roots where shared, and the workspace lockfile.
Kickoff workers own separate crates. Changes stay uncommitted until explicitly
authorised. Future worktrees must receive the uncommitted baseline as described in
the plan; creating a worktree from HEAD alone does not copy this workspace.
