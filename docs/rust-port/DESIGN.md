# Flameshot-rs — Design

> Legacy source is now selectively retained according to [LEGACY-AUDIT.md](../../LEGACY-AUDIT.md).
> Historical references, including deleted files, resolve at Git revision
> `e71d5ed161fd9d1546688f9cfacc8811e1429841`. Remaining C++ is not a supported build.

> Status: draft 1 · Companion documents: [SPEC.md](SPEC.md), [PLAN.md](PLAN.md)

---

## 1. Architectural thesis

Flameshot's capture editor is **not a widget-tree application**. Its central class
paints the screenshot, re-applies every annotation, dims the area outside the
selection with region algebra, and positions its circular buttons with explicit
arithmetic in `ButtonHandler`. There is no Qt layout to reproduce — only a canvas and
a pile of coordinate maths.

That is the single most important fact about this port. It means the editor can be
transcribed *statement by statement* from a source tree we read but never build, and
that the hardest parts are not the UI framework but:

1. **text measurement**, which is load-bearing twice over: once for the text tool, and
   once because `buttonBaseSize() = lineSpacing() * 2.2` scales every control in the
   overlay (§3.4),
2. text **editing** — caret, selection, IME — which the original gets free from
   `QTextEdit` and we must get free from `egui::TextEdit`,
3. per-platform screen capture and the device-pixel-ratio model around it.

Notably **not** on that list: the raster semantics of `QPainter`. A full audit (§3.4)
found 32 `QPainter` methods in use, no transforms, no gradients, three blend modes, one
render hint, six `QPainterPath` objects and no cubic curves. The canvas is the
tractable part.

The settings GUI, by contrast, *is* a widget-tree application — 30 checkboxes, 5 spin
boxes, 4 combo boxes, two colour wheels. It is deliberately the last phase, and it is
the only part that needs a retained-mode widget toolkit.

## 2. Technology selection

### 2.1 Chosen stack

| Layer | Choice | Version |
|---|---|---|
| Window, input, IME, event loop | `eframe` / `egui` on `winit` + `wgpu` | 0.38 / 0.30 |
| Canvas rasteriser | `tiny-skia` | 0.12 |
| Text shaping and layout | `cosmic-text` + `fontdb` | 0.19 |
| SVG icons | `resvg` / `usvg` | 0.51 |
| Image codecs | `image` + `fast_image_resize` | 0.25 / 6.2 |
| macOS capture | `objc2-screen-capture-kit` (direct framework bindings) | 0.3.2 |
| macOS native glue | `objc2-app-kit`, `objc2-core-graphics` | 0.3 |
| Windows capture | `windows-capture` | 2.0 |
| X11 | `x11rb` | 0.14 |
| Wayland portal | `ashpd` | 0.14 |
| wlroots fallback | `libwayshot` | 0.10 |
| Clipboard | `arboard`, `wl-clipboard-rs` | 3.7 / 0.9 |
| Notifications | `notify-rust` | 4.19 |
| Tray and menus | `tray-icon` + `muda` | 0.29 / 0.22 |
| Global hotkeys | `global-hotkey` | 0.11 |
| D-Bus | `zbus` | 5 |
| File watching | `notify` | 9 |
| File dialogs | `rfd` | 0.18 |

### 2.2 Why `egui` as the shell

| Need | What egui gives us |
|---|---|
| Native windows on macOS, Windows, Wayland and X11 with no X server on macOS | via `winit`, which also exposes `with_override_redirect` (X11), `with_transparent`, `with_window_level`, `with_skip_taskbar`, `with_accepts_first_mouse` (so the first click on an unfocused overlay registers — important on macOS) |
| IME for the text tool | winit IME events surfaced through `egui::TextEdit`. The original contains **no IME code whatsoever** — zero hits for `inputMethod*`, `QInputMethod` or `WA_InputMethodEnabled` — because it gets IME free from `QTextEdit`. We need the same freebie, and it is not something to build from scratch |
| Clipboard, focus, multi-window | built in; multiple viewports since 0.24 |
| A widget toolkit for the settings GUI in phase 9 | the full egui widget set, without adding a second UI stack |
| Immediate-mode repaint model | matches Flameshot's "repaint the world each frame" `paintEvent` |

### 2.3 Why `tiny-skia` for the canvas rather than egui's painter

egui's tessellating painter cannot express three things Flameshot depends on:

- `CompositionMode_Multiply` with a global opacity (the Marker tool),
- filling arbitrary paths with a fill rule (arrowheads, rounded rectangles, the
  circle-counter pointer),
- dashed strokes (object-selection decoration).

`tiny-skia` is a Skia subset with the same model as Qt's raster engine: paths with
quadratic and cubic segments, stroking with caps and joins, dash effects, blend modes,
clip paths, and image drawing with filter quality. Rendering the canvas with it and
handing egui a texture gives us QPainter semantics *and* the egui shell.

The audit in §3.4 shows the overlap is better than "subset of Skia covers subset of
Qt": the original uses no transforms, no gradients, three blend modes, one render hint
and six paths, none of them cubic. The single thing `tiny-skia` lacks is a blur, and
there are exactly two blur users (§3.4).

### 2.4 Rejected alternatives

| Option | Why not |
|---|---|
| `cxx-qt` + QML | `cxx-qt-lib` exposes `QPainter`, `QImage`, `QColor`, `QPainterPath` but **no `QWidget`**, so every screen would be rewritten in QML anyway — and it keeps Qt in the dependency graph, which the project explicitly forbids |
| Rust logic + thin C++ Qt shell | forbidden: no C++ |
| GPUI (Zed) | not published as an independent stable crate; Windows support incomplete |
| GTK4 | heavy non-native experience on macOS and Windows; the overlay still needs a raw canvas |
| Slint | good declarative fit for the settings GUI, but the overlay still needs a canvas, so it would mean two stacks; kept as the fallback if egui's multi-viewport proves unreliable |
| winit + `softbuffer` only | viable and lighter, but we would hand-build IME, text editing and the entire settings GUI |

---

## 3. Crate layout

The Cargo workspace lives at the repository root. Current directories are:

```
./
├── Cargo.toml                      workspace
├── Cargo.lock
├── crates/
│   ├── fs-core/        no deps on UI or platform
│   ├── fs-config/      depends on fs-core
│   ├── fs-render/      depends on fs-core
│   ├── fs-platform/    depends on fs-core, fs-config
│   ├── fs-ui/          depends on all of the above
│   └── fs-app/         the binary
├── scripts/            macOS bundling and legacy-audit helpers
└── tests/vectors/      source-derived conformance evidence index
```

The remaining design proposes `crates/fs-cli/` (depending on `fs-core`),
`crates/fs-tools/` (depending on `fs-core`, `fs-render` and `fs-config`) and `xtask/`
for fixture generation and snapshot review. These are planned additions, not current
workspace members. Run Cargo commands from the root; see the [README](../../README.md)
for current build and launch instructions. The executable remains named `flameshot-rs`.

Dependency direction is strictly downward. `fs-core` has no knowledge of rendering,
platform or UI, which is what makes it unit-testable in CI without a display.

### 3.1 `fs-core` — pure logic

Direct ports. Three of them (`dpr`, `monitor_focus`, `resize_handles`) arrive with the
original's QtTest cases transcribed as Rust assertions (§5.3):

| Module | Ports | Notes |
|---|---|---|
| `geometry` | `QRect`/`QPoint`/`QSize` subset | integer rects with Qt's inclusive `right()`/`bottom()` semantics — a classic source of off-by-one when ported naively |
| `dpr` | `DprScaling` | `fit_crop`, `to_device_pixels(Rect)`, `to_device_pixels(f64)`, `to_pixmap_point` |
| `monitor_focus` | `MonitorFocus`, `ActiveMonitorTracker` | index-at-point, follow-cursor resolution, editing latch |
| `resize_handles` | `ResizeHandles` | 8 handles plus `Start`/`End`, `box_of`, `handle_at`, `resized`, `stretched`, `object_cursor` |
| `request` | `CaptureRequest` | mode, delay, tasks bitmask, initial selection, selected monitor |
| `document` | `CaptureToolObjects` | the annotation list and its snapshot semantics |
| `history` | undo stack | snapshot pairs, bounded by `undo_limit` |

**Qt rect semantics warning.** `QRect::right() == x + width - 1`. Every geometry port
must decide once whether to carry Qt's inclusive convention or convert to half-open at
the boundary. Decision: `fs_core::geometry::Rect` is **half-open** internally
(`x..x+w`), with explicit `right_inclusive()`/`bottom_inclusive()` accessors used only
where the original's arithmetic depends on it. The DPR and handle tests will catch
mistakes.

### 3.2 `fs-config` — configuration

```rust
pub struct ConfigHandler { /* settings + error state + watcher */ }

pub trait ValueHandler {
    fn check(&self, raw: &Value) -> bool;
    fn process(&self, raw: Value) -> Value { raw }
    fn fallback(&self) -> Option<Value> { None }
    fn representation(&self, v: &Value) -> String;
    fn expected(&self) -> String;
}
```

`ConfigHandler::value()` isolates invalid fields (SPEC D-24):

```
raw = settings.get(key)
if raw.is_some() && !handler.check(raw) { record_diagnostic(key); return handler.fallback() }
handler.value(raw)                                  // = process() or fallback()
```

Handlers: `Bool`, `String`, `Color`, `BoundedInt`, `LowerBoundedInt`,
`KeySequence`, `ExistingDir`, `FilenamePattern`, `ButtonList`, `UserColors`,
`SaveFileExtension`, `Region`.

#### The QSettings INI codec

This is the part no existing crate provides, and it is load-bearing for F1.

```
crates/fs-config/src/qsettings/
├── ini.rs        section handling (implicit [General] for key names without '/'),
│                 QSettings string escaping, list encoding with ',' and escapes
└── variant.rs    @Variant(...) codec: QDataStream-serialised QVariant
```

`variant.rs` needs only the subset actually used in the file format:
`QVariant<QList<int>>` for the `buttons` key, and `QRect` for the cached last region.
Known variant vectors must be byte-exact; unchanged INI documents preserve their
bytes, while edited files may use canonical equivalent encoding.
The literal `@Variant(...)` blob at `flameshot.example.ini:4` is a known-good
Qt-produced payload and is therefore a free encoder conformance vector — the one place
in the project where a byte-exact expectation can be taken from a committed artefact
rather than derived by reading code.

Key classification quirks to reproduce: a key belongs to `Shortcuts` if it starts with
`Shortcuts/` **or** if the handler's current group is `Shortcuts`; base names are taken
with `QFileInfo::baseName` semantics, which truncate at the first `.`.

### 3.3 `fs-cli` — the argument parser

`clap` is **not** used. The original's help text, error wording and tree semantics are
part of contract F2, and reproducing them through `clap` would be harder than
reimplementing the 409-line parser.

```rust
pub struct CommandArgument { name: String, description: String }
pub struct CommandOption {
    names: Vec<String>, description: String, value_name: Option<String>,
    value: Option<String>, checker: Option<Checker>, error_msg: String,
}
pub struct Node { argument: CommandArgument, options: Vec<CommandOption>, sub: Vec<Node> }
```

Preserved behaviours: options are scoped per node and never inherited; `--help` and
`--version` are honoured only as the last token; a value-taking option consumes the
next token verbatim; option identity for `is_set`/`value` is by content equality
(names + description + value name), not by pointer.

Help rendering is a direct port of `optionsToString`: column width is the maximum over
dashed names (plus `" <valueName>"`) and subcommand names, two-space indent, two-space
gutter, and multi-line descriptions re-indented by `width + 4`.

### 3.4 `fs-render` — the QPainter-equivalent layer

An exhaustive audit of every `QPainter` call in `src/` settles the size of this layer,
and the answer is: **much smaller than a QPainter shim**. 32 distinct `QPainter` methods
are used in the whole program, and the expensive parts of the QPainter model are not
among them.

What the original **never** uses, and therefore never needs implementing:

| Category | Absent |
|---|---|
| Transforms | `scale`, `shear`, `setTransform`, `setWorldTransform`, `resetTransform`, `setViewport`, `setWindow`, `setBrushOrigin` — **the canvas is always identity** |
| Gradients | `QLinearGradient`, `QRadialGradient`, `QConicalGradient` — **zero occurrences**; brushes are `Qt::SolidPattern` only |
| Clipping | `setClipRect`, `setClipping` (only `setClipPath` ×1 and `setClipRegion` ×2 occur) |
| Primitives | `drawPolygon`, `drawConvexPolygon`, `drawPoint(s)`, `drawLines`, `drawRects`, `drawChord`, `drawPie`, `drawTiledPixmap`, `eraseRect`, `strokePath` |
| Text | `drawStaticText`, `drawGlyphRun`, `QStaticText`, `QTextDocument`, `QTextLayout`, `QTextCursor` |
| Paint state | `setBackground`, `setBackgroundMode` |
| Path | `cubicTo`, `arcTo`, `addRect`, `addPolygon`, `addPath`, `addText`, `closeSubpath`, `setFillRule`, `translate`, `boundingRect`, `contains`, boolean ops |

`translate`, `rotate` and `drawControl` appear only in `orientablepushbutton.cpp`, via
`QStylePainter`. That widget is pure Qt styling and is replaced wholesale by an egui
widget, so it imposes nothing on `fs-render`.

Usage counts for what *is* used (`setPen` 42, `setBrush` 16, `setRenderHint` 8,
`drawEllipse` 8, `drawLine` 8, `setOpacity` 7, `setCompositionMode` 7, `drawRect` 7,
`drawText` 7, `setFont` 6, `fillRect` 6, `drawPixmap` 6, `drawRoundedRect` 4,
`drawImage` 4, `save`/`restore` 4 each, `fillPath` 3, `drawArc` 2, `drawPixmapFragments`
2, `setClipRegion` 2, `setClipPath` 1, `drawPath` 1, `drawPolyline` 1) give the API
below directly.

```rust
pub struct Painter<'a> { /* wraps tiny_skia::PixmapMut + a state stack */ }

impl<'a> Painter<'a> {
    pub fn save(&mut self);
    pub fn restore(&mut self);

    pub fn set_pen(&mut self, pen: Pen);
    pub fn set_brush(&mut self, brush: Brush);
    pub fn set_font(&mut self, font: Font);
    pub fn set_opacity(&mut self, a: f32);
    pub fn set_blend(&mut self, mode: BlendMode);
    pub fn set_antialiasing(&mut self, on: bool);
    pub fn set_clip_path(&mut self, p: &Path);
    pub fn set_clip_region(&mut self, r: &Region);

    pub fn pen(&self) -> Pen;              // tools save/restore by value
    pub fn brush(&self) -> Brush;
    pub fn font(&self) -> Font;
    pub fn opacity(&self) -> f32;
    pub fn blend(&self) -> BlendMode;

    pub fn draw_line(&mut self, a: Point, b: Point);
    pub fn draw_polyline(&mut self, pts: &[Point]);
    pub fn draw_rect(&mut self, r: Rect);
    pub fn fill_rect(&mut self, r: Rect, b: Brush);
    pub fn draw_rounded_rect(&mut self, r: Rect, rx: f32, ry: f32);
    pub fn draw_ellipse(&mut self, r: Rect);
    pub fn draw_ellipse_c(&mut self, c: Point, rx: f32, ry: f32);
    pub fn draw_arc(&mut self, r: Rect, start_16th_deg: i32, span_16th_deg: i32);
    pub fn draw_path(&mut self, p: &Path);
    pub fn fill_path(&mut self, p: &Path, b: Brush);
    pub fn draw_image(&mut self, dst: Rect, img: &Image, src: Rect, q: Filter);

    pub fn draw_text(&mut self, r: Rect, align: Align, text: &str);
    pub fn draw_text_unflagged(&mut self, r: Rect, text: &str);
    pub fn bounding_rect(&self, r: Rect, align: Align, text: &str) -> Rect;
}
```

Notes on the shape of that list:

- There is no `set_clip_rect`, no `draw_polygon`, no `translate`/`scale`/`rotate`,
  because nothing calls them. Adding them later is cheap; carrying them now would
  invite tool ports to use transforms the original does not have.
- `draw_ellipse_c` exists because `circlecounttool.cpp:168,174` uses Qt's
  `drawEllipse(center, rx, ry)` overload with integer radii, not the rect overload.
  Converting at the call site would round differently.
- `draw_arc` has exactly two callers, both in `loadspinner.cpp:66,68`
  (full circle, then the animated span). It is kept only so the spinner ports as-is.
- `drawPixmapFragments` has two callers, both in the magnifier
  (`magnifierwidget.cpp:93,173`), both with **a single fragment** created by
  `PixmapFragment::create(pos, srcRect, scaleX, scaleY)`. It therefore collapses to one
  `draw_image(dst, img, src, Filter::Nearest)`; the `QPainter::OpaqueHint` is an
  optimisation hint with no visual effect and is dropped.
- `fill_rect` and `fill_path` take the brush as an argument rather than reading state,
  matching Qt's overloads actually used (`fillRect(r, QBrush)`,
  `fillPath(path, QBrush)`).

#### Qt → `fs-render` mapping

| Qt construct | Where | `fs-render` |
|---|---|---|
| `QPen(color, width, style, cap, join)` | 42 sites | `Pen { color, width, style, cap, join }` → `tiny_skia::Stroke` + `Paint` |
| `Qt::DotLine` | `capturetool.h:220` — the **only** non-solid pen in the tree: `QPen(Qt::white, 1, Qt::DotLine)` over a `QPen(Qt::black, 3)` underlay | `StrokeDash::new([1.0, 2.0], 0.0)` — Qt's dot pattern is `[1, 2]` in pen-width units, and this pen's width is 1 |
| `Qt::NoPen` | `circlecounttool.cpp:171` | `Pen::none()` — skip the stroke pass entirely |
| `QBrush(color)` | 16 sites | `Brush::Solid(Color)`; `Qt::SolidPattern` is the only pattern used |
| `QColor::fromHslF(h, 0.95, 0.5)` | `colorpickerwidget.cpp:83` | `Color::from_hsl` — the "rainbow" swatch is **not** a gradient; it is ~N concentric solid `drawRoundedRect(r, 100, 100)` calls stepping hue (`colorpickerwidget.cpp:72-99`) |
| `CompositionMode_SourceOver` | default everywhere | `BlendMode::SourceOver` |
| `CompositionMode_Multiply` | `markertool.cpp:59,74` | `BlendMode::Multiply` |
| `CompositionMode_Source` | `screengrabber.cpp:887` | `BlendMode::Source` |
| `setRenderHint(Antialiasing, …)` | 8 sites | `Paint::anti_alias`; **the only hint used** — `SmoothPixmapTransform` and `TextAntialiasing` are never set |
| `setOpacity(0.35)` | 7 sites | multiplied into the paint alpha and into image-draw alpha |
| `QPainterPath::{moveTo,lineTo,quadTo}` | arrow, circle-count | `tiny_skia::PathBuilder::{move_to,line_to,quad_to}` |
| `QPainterPath::addRoundedRect` | `rectangletool.cpp:55-66` | `PathBuilder` rounded-rect helper (4 quads, Qt's `Qt::AbsoluteSize` default) |
| `QPainterPath::addEllipse(center, rx, ry)` | `magnifierwidget.cpp:89-91` | `PathBuilder::push_oval` |
| `elementCount()` / `elementAt()` | `arrowtool.cpp:172-173` | the arrowhead path keeps its own `Vec<Point>` alongside the builder; the only consumer is the arrow's bounding box |
| `QRegion(rect).subtracted(rect)` | `capturewidget.cpp:2292`, `colorpickerwidget.cpp:39` | `Region`, a hand-rolled rect-set with `subtract`/`contains`; only rectangular cases occur |
| `QGraphicsBlurEffect` | `pixelatetool.cpp:82-93` | `blur::gaussian(pixmap, radius)`, see below |
| `QGraphicsDropShadowEffect(5, 0, black)` | 3 sites | `shadow::drop(alpha_mask, 5.0, (0,0), color)`, pre-rendered per size |
| `QImage::invertPixels()` | `inverttool.cpp:51-60` | `invert_rgb_unpremultiplied`, see below |
| `QIcon(":/img/material/{black,white}/*.svg")` | `capturetool.h:196-200` | `icons::load(name, Luma)`, `resvg` raster + cache |
| `setStyleSheet` | 25 sites | one typed `Theme`, see below |

#### Pen translation

Qt pen attributes reduce to a small closed set.

| Attribute | Values present | Reference |
|---|---|---|
| Style | `SolidLine`, `DotLine`, `NoPen` | `circlecounttool.cpp:171` for `NoPen` |
| Cap | `FlatCap`, `SquareCap`, `RoundCap` | `arrowtool.cpp:257`, `rectangletool.cpp:50` / `selectiontool.cpp:51`, `circlecounttool.cpp:221` |
| Join | `MiterJoin`, `RoundJoin`, `BevelJoin` (Qt default) | `selectiontool.cpp:51`, `rectangletool.cpp:50` |
| Width | `0`, `1`, `1.5`, `3`, `4`, `height/10`, tool size (1–50) | |

Two translation hazards:

1. **`SquareCap` is Qt's default**, and it extends the line by half the pen width at
   each end. `tiny_skia::LineCap::default()` is `Butt` (Qt's `FlatCap`). Every pen
   constructed without an explicit cap must therefore be built with `LineCap::Square`.
   The rectangle and selection tools state `SquareCap` explicitly
   (`rectangletool.cpp:50`, `selectiontool.cpp:51`); the arrow's curved shaft overrides
   it to `FlatCap` (`arrowtool.cpp:257`); the circle counter's mouse preview uses
   `RoundCap` to fake a dot from a 1-pixel line (`circlecounttool.cpp:221-224`).
2. **Width 0 is cosmetic, not invisible.** `QPen(color(), 0)` at
   `circlecounttool.cpp:144` is Qt's width-0 pen, which always strokes exactly one
   device pixel regardless of transform. `setCosmetic()` is never called anywhere, so
   this is the only cosmetic case. `Pen::width == 0.0` maps to
   `Stroke { width: 1.0, .. }` — correct here because the canvas transform is always
   identity (§3.4 opening), and asserted in the circle-counter draw-call test.

Widths `1.5` and `height/10` confirm pens are floating point, so `Pen::width: f32`.

#### The state stack

Only four `save`/`restore` pairs exist in the whole tree:

| Pair | Purpose |
|---|---|
| `capturewidget.cpp:787,882` | the `WxH+X+Y` indicator block |
| `capturetool.h:205,212` | `drawHandles`, which sets pen and `QBrush(0x1e6fe8)` |
| `circlecounttool.cpp:218,238` | the circle-counter mouse preview (opacity, pen, font) |
| `launcheritemdelegate.cpp:19,24` | the launcher's selected-row highlight |

Only pen, brush, font, opacity and composition mode are ever meaningfully restored,
plus the clip for the magnifier. Most tools do not use `save`/`restore` at all: they
read the property, overwrite it, and write it back by hand
(`markertool.cpp:56-65`, `rectangletool.cpp:47-69`, `circlecounttool.cpp:204-206`,
`texttool.cpp:209-224`, `capturetool.h:217-222`). That is why the getters are in the
API — remove them and five tools stop porting statement by statement.

```rust
#[derive(Clone)]
struct State { pen: Pen, brush: Brush, font: Font, opacity: f32,
               blend: BlendMode, anti_alias: bool, clip: Option<Clip> }
```

`Vec<State>` with `save` pushing a clone and `restore` popping. No transform member,
no pen/brush "origin", no background mode. Qt's `QPainter::save`/`restore` guard
predicate in `paintEvent` (`capturewidget.cpp:781-789`) is a performance hack around
Qt's heavier state stack and is not ported (SPEC §6.2 X-10).

#### Text and measurement parity

`cosmic-text` provides shaping and layout; glyph masks are blitted into the `tiny-skia`
pixmap. The surface is narrow:

- **7 `drawText` calls.** Alignment flags needed: `AlignLeft`, `AlignRight`,
  `AlignHCenter`, `AlignVCenter`, `AlignCenter`, `TextWordWrap`
  (`launcheritemdelegate.cpp:42-44`). One call passes **no flags at all**
  (`capturewidget.cpp:2277`), which in Qt means single-line
  `AlignLeft | AlignTop | TextDontClip` — notably *not* clipped to the rect. That is
  `draw_text_unflagged`, and Q7 in §6 tracks whether to keep it as a distinct entry
  point or normalise it to an explicit `Align`.
- **Measurement APIs used:** `QFontMetrics::boundingRect(QString)`
  (`capturewidget.cpp:2267`, `capturewidget.cpp:804`), `boundingRect(QRect(), 0, text)`
  — multi-line, unconstrained (`texttool.cpp:211-212`, `textwidget.cpp:93-96`),
  `lineSpacing()`, `height()`, and `QPainter::boundingRect(QRect, flags, QString)`
  (`circlecounttool.cpp:187,197`).
  **Not** used: `horizontalAdvance`, `averageCharWidth`, `ascent`, `descent`,
  `tightBoundingRect`, `elidedText`.
- **Font properties set:** family, `pointSize`, `pixelSize`, bold, italic, underline,
  strikeOut, weight (only `Bold` and `Normal`). `QFontDatabase::families()` populates
  the text tool's family combo; `fontdb` replaces it.

```rust
pub fn measure(text: &str, font: &Font) -> Rect;              // boundingRect(QRect(), 0, t)
pub fn measure_single_line(text: &str, font: &Font) -> Rect;  // boundingRect(QString)
pub fn line_spacing(font: &Font) -> f32;
pub fn height(font: &Font) -> f32;
```

**`lineSpacing()` governs the entire capture UI layout, not just text.**

```cpp
// globalvalues.cpp:12-15
int GlobalValues::buttonBaseSize()
{ return QFontMetrics(qApp->font()).lineSpacing() * 2.2; }
```

Every button diameter, icon size, handle radius and margin in the capture editor is
derived from `buttonBaseSize()`: the tool-button icon is `size() * 0.6`
(`capturetoolbutton.cpp:73-76`), the launcher delegate's icon is `* 1.3`, the selection
widget's `MARGIN` is `buttonBaseSize() * 0.6 / 2` (SPEC §5.6), and the global
stylesheet's `border-radius` is `buttonBaseSize() / 2`
(`capturebutton.cpp:50-66`). A `lineSpacing()` that differs from Qt's by one pixel
shifts every control in the overlay.

Qt computes `lineSpacing()` as `ascent + descent + leading`, each rounded from the
platform font engine's values. `fs-render` therefore defines `line_spacing` as
`ceil(ascent) + ceil(descent) + leading` over the resolved default UI font and asserts
it against hand-computed values for the three default UI fonts (`.AppleSystemUIFont`
13pt, Segoe UI 9pt, the fontconfig default) — one assertion per platform, with the
rule stated in the test rather than a single golden number, per SPEC §1.1. All
downstream metrics are then expressed as functions of `button_base_size()` so a single
constant carries any residual discrepancy.

#### Images and the premultiplied-alpha trap

Operations used: `scaled` with `SmoothTransformation` (bilinear) and
`FastTransformation` (nearest), aspect modes `IgnoreAspectRatio`, `KeepAspectRatio`,
`KeepAspectRatioByExpanding`, `scaledToHeight`/`scaledToWidth`,
`transformed(QTransform().rotate(90|270))` — **only those two angles** — `copy(QRect)`,
`fill`, `toImage`, `convertFromImage`, `invertPixels`, `pixel`/`setPixel`, `rect`,
`setDevicePixelRatio`, `save`, `loadFromData`, `grabWindow`. Formats: `Format_RGB32`
and `Format_ARGB32` only; no `convertToFormat`, no pixmap masks, no
`createMaskFromColor`, and no raw scanline access outside the pixelate tool.

`fast_image_resize` covers Smooth/Fast; the two rotations become index permutations.
Note that `antialiasingPinZoom` is **not** a render hint — it selects
`SmoothTransformation` vs `FastTransformation` for the pin window's scale
(`pinwidget.cpp:241-242`).

**The trap.** `QImage::invertPixels()` with the default `InvertRgb` computes
`r = 255-r, g = 255-g, b = 255-b` and leaves alpha alone — and Qt *converts a
premultiplied image to `ARGB32` first*, so the arithmetic happens on straight alpha.
**`tiny_skia::Pixmap` is premultiplied.** Inverting its bytes in place gives wrong
results for every non-opaque pixel. The Invert tool must:

```
unpremultiply → r,g,b = 255-r,255-g,255-b (alpha untouched) → repremultiply
```

Compositing a translucent Marker stroke over an opaque screenshot preserves opacity.
Test that invariant separately from genuinely translucent input buffers. Invert is
verified by pixel assertions as well as its draw-call trace (§5.2), including a
50 %-alpha source fixture and zero-alpha edge cases.

`QImageReader::setAllocationLimit(1024)` (`screengrabber.cpp:78`) raises Qt's decode
allocation cap to 1 GB. Configure the selected Rust decoder's allocation limits
explicitly and account separately for canvas copies and cached composites; do not
assume every decoder has identical defaults or that this is a process-memory limit.
`QImageWriter::supportedImageFormats()` drives the save-extension combo and
`SaveFileExtension` validation, and becomes a static list of the formats `image` is
built with.

#### Blur and shadows

`tiny-skia` has no blur. Both users must be hand-implemented, and there are exactly
two of them.

1. **Pixelate, insecure path, `size() <= 1`** (`pixelatetool.cpp:82-93`): a
   `QGraphicsBlurEffect` on a `QGraphicsPixmapItem` inside a throwaway
   `QGraphicsScene`, rendered **twice** — radius 10, then radius 12, with the
   in-source comment "multiple repeat for make blur effect stronger". The second pass
   composites over the first, so the port must reproduce the double application, not
   a single equivalent radius. The application source does not establish Qt's kernel.
   Specify the Rust approximation, edge treatment and compositing semantics explicitly
   and validate them with synthetic fixtures; see Q10.
2. **Three zero-offset drop shadows**, all `blurRadius 5`, `offset (0,0)`:
   capture buttons in black (`capturebutton.cpp:35-40`), `ImageLabel` in black
   (`imagelabel.cpp:13-19`), and `PinWidget` tinted with the UI colour
   (`pinwidget.cpp:51-54`). These are widget decorations, not canvas content: they are
   rendered once per (size, colour) into a cached texture, so the blur cost is paid at
   startup, not per frame.

No other blur, glow, colourise or opacity effect exists. The
`QGraphicsOpacityEffect`/`QGraphicsBlurEffect` includes in `pinwidget.cpp:11` and
`inverttool.cpp:7-9` are never instantiated (SPEC §6.2 X-08).

#### SVG icons

`QSvgRenderer` is **never used directly**. Qt6::Svg is linked purely so the image-IO
plugin lets `QIcon("…/x.svg")` work. Critically, **there is no runtime recolouring**:
two pre-coloured resource trees exist, `:/img/material/white/` and
`:/img/material/black/`, and `CaptureTool::iconPath` picks between them with
`ColorUtils::colorIsDark(background)` (`capturetool.h:196-200`). 46 icons × 2 trees,
plus 7 application icons = 99 SVGs.

```rust
pub enum Luma { Light, Dark }
pub fn load(name: IconId, luma: Luma, px: u32) -> Arc<Pixmap>;  // resvg, cached by (name, luma, px)
```

Sizes are font-metric-derived, so the cache is keyed on the rasterised pixel size
rather than a fixed set: `buttonBaseSize() * 0.6` for tool buttons
(`capturetoolbutton.cpp:73-76`) and `buttonBaseSize() * 1.3` in the launcher delegate.
Whether to keep both trees or ship one and tint at raster time is Q8 in §6.

**Colour.** `ColorUtils` ports directly: `color_is_dark` is luma
`0.30R + 0.59G + 0.11B ≤ 0.5`; `contrast_color` shifts each channel by `+30` when dark
and `-45` when light, clamped.

#### Theming — 25 stylesheets become one `Theme`

There are **25 inline `setStyleSheet` calls** in the tree, no `.qss` files, and no
`styleSheet` properties in any `.ui`. The CSS surface is small enough to type:
`border`, `border-top`, `border-radius`, `padding`, `background`/`background-color`
(including `rgba()` and `transparent`), `color`, `font-size` (both `px` and `pt`), and
`font-weight`. Pseudo-states: `:hover`, `:pressed:!hover`, `:disabled`. Selectors: by
type, by id (`#content`), by sub-control (`QTabWidget::pane`), plus one
`palette(mid)` reference.

All of it collapses into a struct resolved once per config change and read by both the
egui chrome and `fs-render`:

```rust
pub struct Theme {
    // from config
    pub ui_color: Color,            // uiColor
    pub contrast_ui_color: Color,   // contrastUiColor
    pub contrast_opacity: u8,       // contrastOpacity, the dim outside the selection

    // derived once, by ColorUtils
    pub hover_color: Color,         // contrast_color(ui_color)
    pub on_ui_color: Color,         // white if color_is_dark(ui_color) else black
    pub drop_shadow: Shadow,        // radius 5, offset 0

    // derived from font metrics (buttonBaseSize)
    pub button_base: f32,
    pub button_radius: f32,         // button_base / 2
    pub icon_size: f32,             // button_base * 0.6
    pub margin: f32,                // button_base * 0.6 / 2
    pub button_padding: Padding,    // 3px 8px

    // fixed
    pub panel_bg: Color,            // rgba() literals from the side panel sheets
    pub separator: Color,           // palette(mid)
    pub disabled_fg: Color,
    pub font_sizes: FontSizes,
}
```

The one that matters is the global sheet: `CaptureButton::globalStyleSheet()` is
applied to `qApp` itself (`flameshot.cpp:108-109`, built at
`capturebutton.cpp:50-66`), so it styles every capture-time control at once. Its four
`%` parameters and its literals map one-for-one:

| Sheet parameter | Qt source | `Theme` field |
|---|---|---|
| `background-color: %1` | `m_mainColor.name()` = `uiColor` | `ui_color` |
| `:hover { background-color: %2 }` | `ColorUtils::contrastColor(m_mainColor)` | `hover_color` |
| `border-radius: %3` | `GlobalValues::buttonBaseSize() / 2` | `button_radius` |
| `color: %4` | `colorIsDark(m_mainColor) ? white : black` | `on_ui_color` |
| `padding: 3px 8px` | literal | `button_padding` |
| `CaptureToolButton { border-radius: %3; padding: 0 }` | literal | `button_radius`, zero padding |
| `:pressed:!hover { background-color: %1 }` | literal | pressed == base, i.e. pressing cancels the hover tint |

One trap in that table: the hover colour is `ColorUtils::contrastColor(uiColor)`,
**computed**, not the `contrastUiColor` config key. Both exist, they are usually
different, and `contrastUiColor` is used elsewhere (the `PinWidget` hover, the
selection chrome). `Theme` carries both and never conflates them.

The remaining 24 sheets are per-widget and are folded into the settings-GUI and
side-panel styling in phase 9; none of them parameterises anything `Theme` does not
already carry. Recorded as SPEC §6.3 A-06.

### 3.5 `fs-tools` — the tool model

```rust
pub trait CaptureTool: Send {
    fn kind(&self) -> ToolType;
    fn name(&self) -> &'static str;
    fn description(&self) -> &'static str;
    fn icon(&self) -> IconId;

    fn is_valid(&self) -> bool;
    fn is_selectable(&self) -> bool;
    fn closes_on_button_pressed(&self) -> bool;
    fn shows_mouse_preview(&self) -> bool;
    fn bounding_rect(&self) -> Rect;

    fn process(&self, p: &mut Painter, src: &Image);
    fn draw_search_area(&self, p: &mut Painter, src: &Image) { self.process(p, src) }
    fn draw_object_selection(&self, p: &mut Painter) { /* default decoration */ }
    fn paint_mouse_preview(&self, p: &mut Painter, ctx: &CaptureContext);

    fn draw_start(&mut self, ctx: &CaptureContext);
    fn draw_move(&mut self, pos: Point);
    fn draw_move_with_adjustment(&mut self, pos: Point) { self.draw_move(pos) }
    fn draw_end(&mut self, pos: Point);
    fn pressed(&mut self, ctx: &mut CaptureContext) -> Vec<ToolAction>;

    fn move_to(&mut self, pos: Point) {}
    fn position(&self) -> Option<Point> { None }
    fn handle_at(&self, pos: Point, tol: i32) -> Handle { Handle::None }
    fn begin_handle_drag(&mut self, h: Handle) {}
    fn drag_handle(&mut self, pos: Point) {}

    fn on_color_changed(&mut self, c: Color);
    fn on_size_changed(&mut self, size: i32);
    fn size(&self) -> Option<i32> { None }
    fn handle_wheel(&mut self, delta: i32, adjust: bool, ctx: &mut CaptureContext) -> bool { false }

    fn clone_box(&self) -> Box<dyn CaptureTool>;
}
```

Two structural changes from the Qt version, both reducing accidental complexity:

1. **Signals become return values.** `CaptureTool::requestAction(Request)` becomes
   `-> Vec<ToolAction>`, so the editor's dispatch is an ordinary match rather than a
   signal/slot graph.
2. **`QWidget*` becomes an enum.** `widget()` and `configurationWidget()` become
   `fn editor(&self) -> ToolEditor` where
   `ToolEditor = None | Inline(TextEditorSpec) | Panel(ConfigSpec) | External(ExternalSpec)`.

Shared behaviour lives in three base structs mirroring the original's hierarchy:
`TwoPointTool` (with `ResizeMode::{None, Box, Ends}` and the Ctrl-snap maths),
`PathTool` (point cloud with box stretch), and `ActionTool` (no geometry).

The **registry** collapses the original's three parallel lists —
`ToolFactory::CreateTool`, `iterableButtonTypes`, and the `buttonTypeOrder` priority
map — into a single table:

```rust
pub struct ToolDescriptor {
    pub kind: ToolType,
    pub order: u16,              // was buttonTypeOrder
    pub iterable: bool,          // was iterableButtonTypes
    pub platforms: PlatformSet,  // OPEN_APP excluded on macOS, etc.
    pub make: fn() -> Box<dyn CaptureTool>,
}
pub const TOOLS: &[ToolDescriptor] = &[ /* 24 entries */ ];
```

### 3.6 `fs-platform` — the portable boundary

All `unsafe` lives here. Each capability is a trait with per-OS implementations
selected at compile time.

```rust
pub trait ScreenCapture {
    fn screens(&self) -> Vec<ScreenInfo>;               // logical geometry + reported dpr
    fn grab_full_desktop(&self) -> Result<Capture>;     // composited, no crop
    fn grab_screen(&self, idx: usize) -> Result<Capture>;
    fn preflight_permission(&self) -> PermissionState;
    fn request_permission(&self) -> Result<()>;
}

pub struct Capture { pub pixels: Image, pub physical_size: Size, pub dpr: f32 }
```

| Trait | macOS | Windows | X11 | Wayland |
|---|---|---|---|---|
| `ScreenCapture` | ScreenCaptureKit | Windows.Graphics.Capture | `x11rb` root `GetImage` | portal `Screenshot`, `libwayshot` fallback |
| `Clipboard` | `NSPasteboard` (`public.png`) | `arboard` | X11 selection, daemon-owned | `wl-clipboard-rs`, delayed rendering |
| `Notifier` | tray balloon | tray balloon | `org.freedesktop.Notifications` (async) | same |
| `Tray` | `tray-icon` | `tray-icon` | `tray-icon`/`ksni` | same |
| `Hotkeys` | `global-hotkey` | `global-hotkey` + `RegisterHotKey(VK_SNAPSHOT)` | none (compositor-bound) | none |
| `Autostart` | login items | registry `Run` key | `~/.config/autostart/Flameshot.desktop` | same |
| `SingleInstance` | lock file + UDS | named pipe | abstract UDS | same |
| `OverlayWindow` | `NSWindow` level 26 | borderless top-most | override-redirect | fullscreen per output |

Platform-specific notes that are easy to get wrong:

- **macOS window level.** winit's `WindowLevel::AlwaysOnTop` maps to
  `NSFloatingWindowLevel` (3), which sits *below* the menu bar — the exact problem the
  original worked around. We set level `26` directly through `objc2-app-kit` on the
  `NSWindow` obtained from the raw window handle.
- **macOS permission.** `CGPreflightScreenCaptureAccess` / `CGRequestScreenCaptureAccess`
  must be called before the first grab, as the original does in its constructor.
- **macOS bundle.** A `.app` bundle with an `Info.plist` is required for correct focus
  and activation behaviour; `NSApplication::setActivationPolicy` toggles between
  `Regular` and `Accessory` to show or hide the Dock icon by counting visible windows.
- **Windows DPI.** The original forces `devicePixelRatio = 1.0` on grabbed pixmaps and
  stitches in physical pixels, computing each screen's physical origin by summing the
  rounded physical widths of the screens entirely to its left. That algorithm must be
  carried over verbatim.
- **Linux crop.** Under X11 and Wayland the original derives the real scale from the
  captured image itself (`image_width / total_logical_width`) rather than trusting
  per-screen DPR, because the portal composites the desktop at a single scale. This is
  the behaviour `DprScaling::fit_crop` exists to support.

### 3.7 `fs-ui` — the editor

#### Window model

Use a single overlay on the display under the cursor for the initial macOS editor.
The upstream multi-monitor arming session excludes macOS
(`src/core/flameshot.cpp:189-215`). Windows and Linux follow-cursor mode uses one
overlay per monitor. Additional macOS viewports are a feasibility probe, not an
implicit change to the capture policy.

```rust
struct OverlayWindow {
    monitor: usize,
    armed: bool,            // only the armed one shows help + magnifier
    capture: Arc<Image>,    // shared, grabbed once per session
    canvas: CanvasCache,
    state: EditorState,
}
```

The multi-monitor session reproduces the original's arming protocol: all windows start
dimmed; on X11 and Windows a 50 ms timer polls the cursor position and arms the
window under it; on Wayland, where there is no global cursor position, pointer-enter
events are the only signal. The first press latches a monitor and silently discards the
others. Keyboard events from a non-armed window are forwarded to the armed one.

#### Render pipeline

```
Arc<Image> original            (immutable, grabbed once)
      │
      ├─ compose()  ──────────────►  Image composited
      │     for each tool: read the pre-operation composite, draw into the next state
      │     cached; invalidated by the document's revision counter
      │
      └─ frame()  ────────────────►  tiny_skia::Pixmap
            draw composited
            + live tool (while dragging) or mouse preview
            + object-selection decoration      ← drawn as an overlay pass
            + dim outside selection (region algebra, contrast_opacity)
            + xywh indicator / grid / error message
                    │
                    └── uploaded as an egui texture, drawn full-window
```

Two deliberate improvements over the original, both recorded in SPEC §6.3 and both
invisible in output. **A-01**: the original bakes the object-selection decoration
*into* the composited pixmap, forcing a full re-composite whenever the selection
changes; we draw it as a separate overlay pass. **A-02**: the original re-applies every
committed tool to the whole image on every change (its own `// TODO` acknowledges the
cost); cache keys include the preceding composite's revision, so changing an earlier
object invalidates downstream image-dependent effects. Neither changes the
draw-call sequence any single tool emits, which is what §5.2 asserts.

Chrome — the circular tool buttons, side panel, colour picker, magnifier, overlays —
is drawn as egui widgets positioned absolutely at the coordinates `ButtonHandler`
computes, so the layout algorithm ports unchanged while egui handles hover, focus and
hit-testing.

#### The text tool has two renderers, and only one of them is output

A fact that changes how the text tool is built: the in-canvas editor is a `QTextEdit`
(`textwidget.cpp`), but **the committed pixels do not come from it**. On commit the
tool rasterises with `QPainter::drawText` (`texttool.cpp:220`) into the composited
image. The widget is a live preview; the painter is the renderer.

So the port uses an `egui::TextEdit` for editing — which brings IME, selection, and
the platform's own caret behaviour — and `fs_render::Painter::draw_text` for the
commit. The two need not agree pixel-for-pixel; they must agree on **metrics**, since
the editor sizes itself from `boundingRect(QRect(), 0, text)` plus `lineSpacing()`
padding (`textwidget.cpp:93-96`) and the committed `m_textArea` is sized from the same
measurement plus a margin (`texttool.cpp:211-215`). Sharing outer measurements alone
does not align egui's and cosmic-text's internal layout. The text spike must verify
caret positions, wrapping, fallback fonts and IME preedit against exported layout,
and provide a layout adapter or explicit tolerances before accepting this integration.

`QTextDocument`, `QTextLayout`, `QTextCursor` and `QStaticText` are never used, so
there is no rich-text model to port: the tool holds a `String`, a `Font`, a `Color`
and an `Align`. The only key interception is `textwidget.cpp:21-50`, which claims
`Escape` and the four word/line deletion sequences (`DeleteStartOfWord`,
`DeleteEndOfWord`, `DeleteEndOfLine`, `DeleteCompleteLine`) in `ShortcutOverride` so
`Ctrl+Backspace` deletes a word instead of firing the editor's cancel shortcut. That
becomes an explicit precedence rule in the editor's key dispatch: while the inline text
editor has focus, those five sequences are consumed before the shortcut table is
consulted.

#### Replacing nested event loops

The original runs three nested `QEventLoop`s on the hot path: waiting for the portal's
D-Bus `Response`, the blocking monitor picker, and the config resolver dialog. Rust has
no re-entrant event loop, and that is a feature. Each becomes an explicit state:

```rust
enum AppState {
    Idle,
    AwaitingCapture { request: CaptureRequest, started: Instant },
    PickingMonitor { thumbnails: Vec<Thumbnail>, request: CaptureRequest },
    Editing { session: CaptureSession },
    ResolvingConfig { errors: Vec<ConfigError>, pending: Box<AppState> },
}
```

The portal request becomes an async task on a small executor whose completion posts an
event to the UI; the 15-second watchdog becomes a deadline check in the state.

#### Input state machine

`EditorState` reproduces the original's flags verbatim (`mouse_is_clicked`,
`new_selection`, `moving_selection`, `preview_enabled`, `adjustment_pressed`,
`active_button`, `active_tool`, `resize_handle`, `start_move`, …) and the ordered
press sequence:

1. latch the monitor
2. activate the window (skipped on Wayland)
3. reset move tracking
4. colour picker open → swallow
5. **resize-handle hit test first** (handles may lie outside the capture area)
6. press outside the selection centre → deselect the layer
7. right button → colour picker
8. left button → try to start a draw
9. tool widget open and press outside it → commit
10. select the object under the cursor

### 3.8 `fs-app` — the binary

```
main()
 ├─ no args  → daemon mode: tray, hotkeys, IPC server, event loop
 └─ args     → parse with fs-cli
      ├─ --help / --version      → print, exit 0
      ├─ launcher                → launcher window
      ├─ gui / screen / full     → single-instance guard, build request,
      │                            run capture, exit with E_OK / E_ABORTED
      └─ config                  → flags mutate config, or open the settings GUI
```

The original deletes its `QCoreApplication` and constructs a `QApplication` in its
place after parsing (`reinitializeAsQApplication`, marked `// TODO find a way so we
don't have to do this`). We simply do not create a window system connection until we
know we need one.

---

## 4. Qt → Rust idiom mapping

| Qt construct | Replacement | Notes |
|---|---|---|
| `QObject` signals/slots | return values, or `crossbeam-channel` where genuinely async | no signal graph |
| `QPointer<T>` auto-nulling | `Option<ObjectId>` into a slab | the original even documents that `destroyed()` fires before the `QPointer` clears |
| `QUndoStack` + `QUndoCommand` | `Vec<(Snapshot, Snapshot)>` | the original already stores full snapshots |
| `QTimer::singleShot` | deadlines checked in the frame loop | used for `--delay`, the 400 ms tray-menu hide, the 500 ms clipboard safety net, the 24 h update poll |
| `QPropertyAnimation` | tween + `Context::request_repaint_after` | selection 200 ms `InOutQuad`, button emerge 80 ms, panel slide 300 ms |
| `QSettings` | `fs-config` with its own INI codec | |
| `QSharedMemory` instance mutex | lock file with stale detection | the original attaches-then-deletes on Unix to clean up after a crash |
| `QDataStream` | `fs-config::qsettings::variant` for the file format; a versioned format for IPC | |
| `QEventLoop` nesting | explicit `AppState` | §3.7 |
| `setStyleSheet` | one typed `Theme` | 25 inline sheets, no `.qss`, no `.ui` style properties; see §3.4 |
| `QGraphicsEffect` | `blur::gaussian` / `shadow::drop` | one real blur (double-applied) and three zero-offset shadows; §3.4 |
| `QStylePainter` / `drawControl` | egui widgets | only `orientablepushbutton.cpp`; replaced wholesale |
| `QTranslator` / `.qm` | Fluent or gettext, converted from the 50 `.ts` files | phase 9 |
| `qApp->applicationDirPath()` | `std::env::current_exe` | |
| `QStandardPaths` | `directories` | config, cache, pictures |
| `tr()` | `t!()` macro over the i18n backend | phase 9; until then English literals behind the same macro |

---

## 5. Testing strategy

There is **no reference binary**. The C++ tree is read, never built and never run
(SPEC §1.1), so nothing in this project compares two implementations. Every expected
value is transcribed from the source by hand and carries a `// ref:` citation; a test
without a citation is not evidence of fidelity.

That constraint is less limiting than it sounds, because the thing we actually want to
pin down is the **drawing program** — which primitives, in which order, with which pen
— and that is fully readable from `process()`. Pixel diffing was never going to assert
it anyway: antialiasing coverage values are not portable between rasterisers, so a
pixel comparison would have been thresholded into uselessness.

### 5.1 Layers

| Layer | Mechanism | Contract |
|---|---|---|
| Pure logic | `cargo test` in `fs-core`, `fs-config`, `fs-cli` — no display required | F4, F5 |
| Rendering | three-layer structural verification, §5.2 | F3 |
| CLI | `cargo insta` snapshots of stdout/stderr/exit code over an argv fixture list, each hand-derived from `commandlineparser.cpp` | F2 |
| Config | round-trip byte diff over an `.ini` corpus, plus parsed-value assertions written from `confighandler.cpp:72-216` and `valuehandler.cpp` | F1 |
| Conformance vectors | transcribed QtTest suites, `path_option.sh`, the `@Variant` blob | F1, F4, F5 |
| Platform | manual checklists per OS, plus headless smoke tests in CI where a display is available | — |

### 5.2 Rendering verification: three layers

Per SPEC §4 F3, each tool is verified structurally, not differentially.

**(a) Draw-call tracing.** `Painter` is generic over a sink, and the test sink records
every call:

```rust
#[derive(Debug, PartialEq)]
pub enum Call {
    Save, Restore,
    SetPen(Pen), SetBrush(Brush), SetFont(Font),
    SetOpacity(OrderedF32), SetBlend(BlendMode), SetAntialiasing(bool),
    SetClipPath(Path), SetClipRegion(Region),
    DrawLine(Point, Point), DrawPolyline(Vec<Point>),
    DrawRect(Rect), FillRect(Rect, Brush), DrawRoundedRect(Rect, OrderedF32, OrderedF32),
    DrawEllipse(Rect), DrawEllipseC(Point, OrderedF32, OrderedF32),
    DrawArc(Rect, i32, i32),
    DrawPath(Path), FillPath(Path, Brush),
    DrawImage { dst: Rect, src: Rect, filter: Filter, digest: u64 },
    DrawText(Rect, Align, String), DrawTextUnflagged(Rect, String),
}
```

Each tool then asserts its exact sequence, transcribed from its `process()`. The
Marker tool, in full, is the pattern:

```rust
// ref: src/tools/marker/markertool.cpp:53-66
assert_eq!(trace, [
    Call::SetBlend(BlendMode::Multiply),
    Call::SetOpacity(0.35.into()),
    Call::SetPen(Pen::new(color, size)),          // SquareCap, BevelJoin: Qt defaults
    Call::DrawLine(p1, p2),
    Call::SetPen(saved_pen),
    Call::SetOpacity(1.0.into()),
    Call::SetBlend(BlendMode::SourceOver),
]);
```

This catches wrong order, wrong pen, wrong blend mode, a missing primitive and a
forgotten state restore — the failure modes that actually occur when porting a
`process()` — and is immune to rasteriser differences. It is also where the audit's
hazards become assertions: the `SquareCap` default, the width-0 cosmetic pen at
`circlecounttool.cpp:144`, the `NoPen` branch at `circlecounttool.cpp:171`, the
`FlatCap` override at `arrowtool.cpp:257`, and the **two** blur applications at
`pixelatetool.cpp:82-93`.

Tools whose `process()` is a pixel operation rather than a draw sequence — Invert,
Pixelate, and the Marker-over-Invert interaction — assert on pixel values directly,
including the premultiplication round-trip described in §3.4.

**(b) Numeric geometric assertions.** Where the drawing program alone is not the whole
contract:

| Assertion | Reference |
|---|---|
| Straight arrowhead vertices and base width `ArrowWidth + thickness*2` | `arrowtool.cpp:20-54` |
| Curved arrowhead: notch depth `min(baseDistance*0.45, halfWidth)`, control points at `±halfWidth*0.25` | `arrowtool.cpp:72-99` |
| `getShorterLine` length including the `thickness/4` degenerate hack | `arrowtool.cpp:57-69` |
| Arrow bounding rect from path element iteration, with the `size()<=1 ? 1 : round(size()/2+0.5)` offset | `arrowtool.cpp:165-180` |
| Rounded-rect corner radius == `size()`, offset == same expression, and the `size()==0` → `drawRect` branch | `rectangletool.cpp:44-69` |
| Circle-counter bubble radius `size() + THICKNESS_OFFSET`, outline ring `+ PADDING_VALUE`, diamond pointer vertices from `line.normalVector()` | `circlecounttool.cpp:139-161` |
| Circle-counter font-shrink loop: terminates, decrements by 1, bails at `fontSize == 0` | `circlecounttool.cpp:186-199` |
| `buttonBaseSize()` and everything derived from it | `globalvalues.cpp:14` |
| Pixelate block size `max(dim * (0.5 / max(1, size()+1)), 1)` | `pixelatetool.cpp:70-78` |

These are plain `assert_eq!`s on values returned by `fs-core`/`fs-render`, with no
rendering involved.

**(c) Reviewed snapshot images.** One PNG per fixture via `cargo insta`, reviewed by
eye **once** against the cited source and then frozen. Their job is to catch
regressions, not to prove initial correctness — the review is the contract, the file is
only its record (SPEC §1.1). Antialiasing is never asserted pixel-exactly; where visual
intent depends on it, the assertion lives in layer (a) or (b) instead.

The fixture matrix: for each of the 24 tools, 3 source images (solid, photo,
translucent-over-photo — the last one exercises the premultiplication path) × 4
geometries (small, large, inverted, degenerate) × 3 sizes (1, default, 50) × 2 colours
(light on dark, dark on light). Plus tool-specific axes: `arrowStyle` 0/1 ×
`reverseArrow`, circle counter with and without pointer and outline, pixelate
secure/insecure × `size()<=1`, text with multiple lines and mixed scripts. Snapshots
are generated headlessly — `fs-render` needs no display — so the whole matrix runs in
CI on every platform.

### 5.3 Conformance vectors transcribed from the tree

Five artefacts in the C++ repo are already executable specifications. Transcribing them
gives us the original's own test data at no cost, and these are the only places where
expected values were authored by upstream rather than by us.

| Source | Size | Becomes |
|---|---|---|
| `tests/tst_dprscaling.cpp` | 242 L | `fs-core::dpr` tests; every `QCOMPARE` → `assert_eq!` with the same inputs, including the 199 split points |
| `tests/tst_monitorfocus.cpp` | 194 L | `fs-core::monitor_focus` tests; the L-shaped mixed-DPR layout and the tracker latching cases |
| `tests/tst_resizehandles.cpp` | 370 L | `fs-core::resize_handles` tests; all 8 handles, tolerance boundary, flipping, one-pixel rule, `stretched` mirroring |
| `tests/path_option.sh` | 8 cases | `fs-app` integration test for F5; the script states its own expected outputs (nonexistent dir, PWD-relative, absolute, `..` normalisation, dir → pattern, missing suffix, `.jpg` honoured, `_NUM` numbering) |
| `flameshot.example.ini:4` | 1 blob | the `@Variant` `QList<int>` encoder vector (§3.2) — byte-exact, Qt-produced |

`tests/action_options.sh` is **not** transcribed as-is: it drives a live capture
through a window manager and asserts on side effects. Its intent is covered by the F2
argv snapshots plus the export-task ordering tests in `fs-core::request`.

The config corpus for F1 is assembled from: the developer's own installed
`flameshot.ini`, `flameshot.example.ini`, one hand-written file per `ValueHandler`
exercising valid / invalid / missing, deliberately broken files that must trip the
global error state, and legacy files carrying `captureActiveMonitor` to exercise
`migrateLegacyOptions`.

### 5.4 What `xtask` is for now

It no longer builds or drives anything. It is a fixture and review tool:

```
cargo xtask gen-fixtures     # render the F3 matrix into tests/vectors/, for insta review
cargo xtask review           # wrapper over `cargo insta review` with a side-by-side
                             #   contact sheet of changed PNGs, since eyeballing a diff
                             #   of antialiased edges in a terminal is useless
cargo xtask gen-config-corpus  # expand the handler matrix into .ini files
cargo xtask check-citations  # every #[test] in the fidelity suites carries a
                             #   `ref: src/…:LINE` comment, and every cited line exists
```

`check-citations` is the one that keeps SPEC §1.1 honest: it parses the test sources
for `ref:` comments, resolves each path and line against the vendored C++ tree, and
fails on a citation that points at nothing. It reads the tree; it never compiles it.

---

## 6. Open design questions

### 6.1 Resolved

| # | Question | Resolution |
|---|---|---|
| Q1 | Replicate the original's O(n) full re-composite per change, or cache per object? | **Cache per object**, keyed by a revision counter. Settled as SPEC §6.3 A-02; the original's own `// TODO` acknowledges the cost. Observable output is unchanged, and the draw-call traces of §5.2 are what prove it. |
| Q2 | Bake the object-selection decoration into the composite, or draw it as an overlay pass? | **Overlay pass.** Settled as SPEC §6.3 A-01. Removes the full re-composite on every selection change. |
| Q6 | Ship the 99 SVGs embedded or on disk? | **Embedded** via `include_bytes!`, rasterised by `resvg` and cached by `(name, luma, px)`. |

Hit testing is likewise no longer a question: SPEC §5.6 mandates the original's
render-to-mask probe (top-down into a transparent buffer, non-zero alpha within radius
3, retried at 5, +5 handicap for text). It is cheap with a CPU rasteriser and avoids 24
new geometric code paths that could disagree with the renderer, so there is nothing to
decide.

Questions the bugs-fixed direction removed outright: whether to reproduce
`std::mt19937`-dependent Pixelate output (no — D-08 specifies a portable PRNG), whether
to keep the exit-code-0 parse failure (no — D-09), and whether the render tests should
tolerate the original's known rendering defects (there are none left to tolerate; §5.2
asserts the *intended* program).

### 6.2 Open

| # | Question | Default if unresolved |
|---|---|---|
| Q3 | Byte-compatible `QDataStream` IPC, or a versioned replacement? | versioned replacement, with an accepting shim for the legacy empty-interface calls (SPEC F6 makes byte compatibility a stretch goal, so this may stay open permanently) |
| Q4 | egui multi-viewport for the per-monitor overlays, or one winit window per monitor driven directly? | **the phase-3 spike.** Validate egui viewports against override-redirect, `NSWindow` level 26 and per-output fullscreen; fall back to raw winit windows each rendering its own egui context. This is the one decision that could still move the stack. |
| Q5 | i18n backend: Fluent or gettext? | Fluent, with a `.ts` → `.ftl` converter over the 50 translation files |
| Q7 | Reproduce Qt's no-flag `drawText` as a distinct `draw_text_unflagged`, or normalise it to explicit flags? | Qt's no-flag form means `AlignLeft \| AlignTop \| TextDontClip` — single-line, **unclipped**, so text overflows the rect instead of being cut. The one caller (`capturewidget.cpp:2277`, the error message) passes a rect deliberately padded by `+100` in both axes, so clipping never actually bites and `AlignLeft \| AlignTop` would be observationally identical. **Default: keep the distinct entry point** for one release so the draw-call trace reads like the source, with a comment pointing here; collapse it if no second caller appears. |
| Q8 | Keep both pre-coloured icon trees, or ship one and tint at raster time? | The original has no runtime recolouring at all: two trees, picked by `colorIsDark` (`capturetool.h:196-200`). Since `resvg` already rasterises at runtime, tinting a single tree would halve the embedded payload (46 files instead of 92) and make a future third theme free — but the two trees are not guaranteed to be pure white-on-transparent and pure black-on-transparent, and any icon with a second colour would silently flatten. **Default: ship both trees** (behaviour-preserving, no audit required); revisit once the 46 SVGs have been checked for multi-colour fills. |
| Q9 | How closely must `line_spacing()` track the original layout? | Use controlled-font fixtures and document tolerances from the Rust text spike. Derive chrome metrics consistently from `button_base_size()`; exact agreement with unexecuted Qt platform-font metrics is not an acceptance claim. |
| Q10 | Which blur approximation? | Validate a documented Rust kernel with impulse, constant-colour and edge fixtures. The source establishes two renders at radii 10 and 12, not Qt's kernel implementation. Preserve the compositing order; visual obscuring must not be treated as proof that underlying content cannot be recovered. |
