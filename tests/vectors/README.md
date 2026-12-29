# Evidence for the initial implementation

Historical C++ references in this index and Rust test comments resolve at commit
`e71d5ed161fd9d1546688f9cfacc8811e1429841`. Covered source and QtTest files have been
removed from the working tree following the [legacy audit](../../LEGACY-AUDIT.md).
Use `git show <revision>:<path>` to inspect the original; the Rust tests are retained.
The Cargo workspace and `crates/` are at the repository root. Run `cargo test --workspace`
there; see the [README](../../README.md) for development commands.

| Package | Read-only upstream references | Intended verification |
|---|---|---|
| Geometry | `tests/tst_dprscaling.cpp`, `tests/tst_monitorfocus.cpp`, `tests/tst_resizehandles.cpp` | Fractional DPR, edge sharing, negative origins, monitor latch, resize crossings |
| Configuration | `src/utils/confighandler.cpp`, `src/utils/valuehandler.cpp`, `flameshot.example.ini` | Defaults, typed validation, INI escaping, legacy button payload |
| Preview | `src/widgets/capture/capturewidget.cpp`, tool implementations | Gesture lifecycle, undo/redo and document branching; visual parity still pending |
| Development CLI | SPEC D-09 and PLAN kickoff | Invalid invocation returns failure, no implicit GUI launch, read-only checking |

## Deliberate corrected vectors

- SPEC D-24: a malformed configuration field cannot invalidate unrelated valid fields.
  Parser tests also require unknown values to survive an unchanged round trip.
- SPEC D-25: `fit_crop(100×1000, 200×200, 1)` yields `100×200`, unlike the original
  whole-budget replacement. Independent-axis sweeps assert non-enlargement.
- SPEC D-09: invalid development CLI arguments return status 1.

The preview's gesture and history tests are Rust design invariants; they do not
claim matching Qt rendering or complete original interaction semantics.

## Circular toolbar

The perimeter order and internal fallback derive from
`src/widgets/capture/buttonhandler.cpp:70-167`; circular backgrounds and the 60% icon
ratio derive from `capturebutton.cpp` and `capturetoolbutton.cpp`. The preview embeds
the original SVGs rather than substituting text glyphs. Layout tests check narrow and
full-canvas selections, every corner, non-overlap and individually occupied input
regions. This establishes layout invariants, not a pixel-identical Qt rendering claim.

## Image-backed editor

- Renderer fixtures check ordered composition, straight/premultiplied conversions,
  crop bounds and PNG round trips independently of the window toolkit.
- Native backend tests cover buffer conversion and validation without invoking
  ScreenCaptureKit, permission APIs or monitor enumeration.
- CLI invalid-argument tests ensure rejected capture requests fail before native calls.
- Image-editor headless checks exercise selection-to-pixel mapping and export state.

Native capture, permission prompts, save dialogs and fullscreen behaviour are not
proven by these tests; native runtime evidence must be recorded separately.

## Native capture overlay

Capture mode carries the stable display ID from ScreenCaptureKit into window setup.
Match NSScreen by display ID and use its full frame, not the visible/work area.
Overlay mapping tests must cover Retina scale and negative monitor origins: the
viewport has no panel margins and screenshot pixels map across its complete extent.
Headless checks verify that capture mode has no preview headings/help layout and that
Escape can close it. Native tiling-manager behaviour and Space transitions still
require manual validation; test success alone is not that evidence.

## Text annotation evidence

Enter-to-copy checks cover valid/missing capture selections, active text drafts,
Shift+Enter newlines, sidebar field focus and IME composition confirmation. The
number-toolbar regression inspects painted text so a valid SVG containing an ignored
`<text>` element cannot silently leave the tool's glyph blank again.

Live effect tests additionally exercise bounded latest-only worker requests,
cancellation, completion without another pointer movement, and preview/export mode
selection. Sidebar tests assert a fixed full-image coordinate system, contextual
controls and Space routing to text when appropriate. Transparent input tests assert
that the editor paints no popup background or instructional panel over the image.

Text tests cover multiline/accented content, shared committed raster and exported
pixels, clipping, preceding-text blur composition, draft cancellation/commit,
undo/redo and input shortcut precedence. Native IME sessions and actual pasting into
external applications remain manual checks; headless text events do not establish
complete platform input-method compatibility.

## Move responsiveness checks

`move_uses_latest_pointer_without_accumulating_delta_or_frame_delay` feeds multiple
pointer movements in one UI frame and verifies the current rectangle against the
last position and original grab offset, followed by release in the next frame.
This detects input-state lag; it does not measure macOS compositor latency.
Use the release bundle for the manual comparison: move a selection without annotations,
then repeat over a document with strokes, on the same monitor/refresh-rate setting.
Do not infer lower motion-to-photon latency solely from optimised compiler settings.

Source files establish upstream behaviour. Corrected behaviour cites the specification
decision instead. Rust snapshots and passing unit tests alone do not establish native
capture or visual equivalence. The original QtTest and shell scripts are never run.
