# Flameshot Rust port

Implementation of the [Rust port plan](docs/rust-port/PLAN.md). The Cargo workspace is
at the repository root and is
independent of the existing C++ build. It does not build, link to or launch Flameshot
or Qt.

The legacy C++ tree is now a partial reference corpus. The
[Legacy audit](LEGACY-AUDIT.md) lists every remaining feature
and its source file, plus the evidence for removed files. Shared SVGs, translations
and licences remain preserved. Use Cargo here; root CMake/Nix/package recipes are
historical references and are not supported build entrypoints for this branch.
The original project README is preserved as [historical upstream documentation](docs/UPSTREAM-README.md).

## Development

Use Rust 1.95 or later (required by eframe 0.38.1). Run the following commands from
the repository root:

For interactive smoothness comparisons use `cargo run --release -p flameshot-rs --
gui --monitor 0` (or `preview`). The bundle builder also uses the release profile.
Development builds enable basic optimisation for application code and full
optimisation for dependencies, while retaining debug checks. The first rebuild
after changing profiles takes longer; neither optimisation nor a headless test
establishes display/input latency on its own.

```sh
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all --check
```

The workspace contains pure geometry (`fs-core`), a configuration codec (`fs-config`),
a tiny-skia image renderer (`fs-render`), native capture (`fs-platform`), the eframe
editor (`fs-ui`) and the development entrypoint.

```sh
cargo run -p flameshot-rs -- --help
cargo run -p flameshot-rs -- config --check /path/to/flameshot.ini
cargo run -p flameshot-rs -- preview
cargo run -p flameshot-rs -- preview --config /path/to/flameshot.ini
cargo run -p flameshot-rs -- monitors
cargo run -p flameshot-rs -- request-permission
cargo run -p flameshot-rs -- gui --monitor 0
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

The embedded toolbar assets come from `data/img/material/` in this repository;
their attribution and Apache-2.0 licence remain in that directory's `README.md` and
`LICENSE.txt`. Build this workspace within the repository so those assets are available.

## Native image editor

### macOS permission identity

`cargo run` launches a command-line executable, not an app bundle. macOS may attribute
its request to the terminal host (Terminal, iTerm, an IDE or another terminal app).
It may open the normal privacy settings list without adding a `flameshot-rs` entry.
Permission granted to the installed original Flameshot does not authorise this port.

For a distinct application identity, build the development bundle:

```sh
python3 scripts/bundle-macos.py
open -n "target/macos/Flameshot Rust.app" --args request-permission
```

The script prints the actual bundle path if `CARGO_TARGET_DIR` is customised. In
**System Settings → Privacy & Security → Screen Recording / Screen & System Audio
Recording**, enable **Flameshot Rust**. If it is absent and a **+** button is available,
use it to select the generated `.app` (Cmd+Shift+G lets you enter its directory).
Quit and reopen the authorised app, then launch through the same bundle:

```sh
open -n "target/macos/Flameshot Rust.app" --args gui
```

Do not switch back to `cargo run` expecting it to share the bundle's permission.
The development bundle is ad-hoc signed by default, not notarized; rebuilding can
invalidate its previous permission. `FLAMESHOT_CODESIGN_IDENTITY` can select an
installed signing identity. The builder neither launches the app nor requests access,
and does not modify TCC settings or the installed original Flameshot.

### Capturing and editing

`gui` captures the requested macOS display before opening the editor. The native
backend uses Apple's ScreenCaptureKit through Rust `objc2` bindings, requires macOS
14 or later and Screen Recording permission. Use `request-permission` explicitly
to request first-time access. Capture and monitor listing preflight permission
without presenting a prompt. If permission is denied, follow the
error message to enable it in System Settings and restart the invoking application.
`monitors` lists the indices accepted by `--monitor`; index 0 is the development
default, not a guarantee of the display under the cursor. Other operating systems
return an explicit unsupported-platform error for now.

The image-backed editor keeps the screenshot in static GPU textures and draws live
annotations as egui vector shapes, using the same interactive path as the preview.
Tiny-skia composes annotations at full resolution when exporting PNG.
Its Save button (or Cmd/Ctrl+S) opens a PNG save dialog; selection decoration, buttons
and dimming are excluded from the output. The synthetic preview remains available
independently and still opens in a normal decorated window.

`gui` now uses a borderless floating overlay on the captured display, covering its
full frame including the menu bar and Dock. The captured image fills the viewport
without editor headings, padding or preview help. Outside the selection it is dimmed,
so selection appears to happen directly on the desktop. It uses a native floating
window rather than macOS fullscreen mode, avoiding a new fullscreen Space. Escape
exits the capture once transient editing controls are dismissed.

### Copy, blur and number stamps

- **Copy** (first toolbar button, Enter or Cmd/Ctrl+C): copies the selected region including
  annotations to the macOS clipboard and closes the capture overlay on success.
  Copy errors retain the editor. Native clipboard writes are not exercised by tests.
- **Blur** (`B`): drag a rectangle to preview the effect while moving. A background
  worker computes the latest requested region without blocking pointer interaction;
  large captures use a reduced-resolution live preview, replaced by the full-resolution
  result on release. In the sidebar choose **Gaussian
  blur** for a smooth defocus or **Pixelate** for square blocks. Prior annotations
  are affected; later annotations stay sharp. These are visual effects, not secure
  redaction.
- **Number stamp** (`N`): click to place 1, 2, 3… in coloured circles. Undo/redo and
  branching update the next number from the current document; clearing resets it to 1.
  Colour and size controls apply to subsequent stamps. Numbers use the same raster
  in the editor and exported image.

All three appear before the existing toolbar tools in the requested order. Copy and
blur require a real captured image and are disabled in the synthetic preview; number
stamps also work in the preview. Blur regions and stamps participate in undo/redo and
are included identically in PNG/clipboard export.

Current limits: one monitor per capture, no live recapture, and PNG-only export.
The native save dialog controls destination/overwrite confirmation; automatic filename
patterns and fixed save paths are not wired yet. Full-image rendering and PNG writing
are currently synchronous during export. Moving/resizing the selection and drawing no
longer rerasterize or reupload the full screenshot. Each decoded image buffer is
limited to 256 MiB. Preview and exported stroke antialiasing may differ between egui
and tiny-skia; their geometry and document data remain shared.
Screenshot textures are uploaded on the first rendered frame, after the GPU limits
are available. Images exceeding the texture-side limit are displayed in tiles while
the saved PNG retains the original pixel resolution.

Automated checks never invoke capture, request permissions or open native dialogs.
Native runtime and visual acceptance require an explicit manual run. No installed
Flameshot binary is used for validation.

## Text tool

Choose the circular text icon or press `T`, then click inside the selection. The
transparent inline editor sits directly on the image, without a popup frame or help
box. It accepts multiple lines (`Shift+Enter`), accents and clipboard text. Use
`Cmd/Ctrl+Enter` or click outside to commit; `Enter` commits and copies the capture.
`Esc` cancels the draft before closing
anything else. Colour and text size are editable while composing. Double-click a
committed text annotation to edit it again. Each commit is one undo step.

Copy/Save buttons include pending text by committing it first. While typing,
`Cmd/Ctrl+C` remains the text editor's copy command, rather than exporting the capture.
Committed text uses a shared cosmic-text raster in the overlay, PNG and clipboard;
the live egui input may have slightly different font metrics. System fallback fonts
determine availability for scripts outside the embedded font's coverage.
This first text tool uses a fixed monospace family, with size 8–200 pixels. Font
selection, bold/italic and alignment controls remain future additions. Empty drafts
are discarded; oversized drafts produce a visible error and remain editable.

## Tool sidebar

Press **Space** or the gear button to toggle the sidebar. It overlays the left edge
without resizing the captured image or changing its coordinates. While editing text,
Space inserts a space; use the gear to adjust settings without leaving the text draft.
Controls follow the active tool: stroke colour/thickness, number colour/size, text
colour/font size, or blur mode and radius/block size. Selection mode does not expose
irrelevant drawing controls. Each size category retains its own value when switching.
The sidebar groups controls under an active-tool header, includes preset colour
swatches plus custom colour, editable size values, and compact shortcut hints.
Number stamps display the next number in a coloured preview; their toolbar button
draws its digit explicitly so it remains recognisable without SVG text support.

## Parallel work ownership rules

The integrator owns manifests, crate roots where shared, and the workspace lockfile.
Kickoff workers own separate crates. The integrator commits and pushes completed,
validated implementations under the user's standing authorisation. Future worktrees
must receive the uncommitted baseline as described in
the plan; creating a worktree from HEAD alone does not copy this workspace.
