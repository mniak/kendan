# Flameshot-rs — Specification

> Source retention update: the user requested pruning legacy files whose behavior is
> covered or obsolete. The [legacy audit](../../LEGACY-AUDIT.md) supersedes earlier blanket
> retention requirements. Removed-source citations resolve at Git revision
> `e71d5ed161fd9d1546688f9cfacc8811e1429841`; retained C++ is reference-only.

> Status: draft 1 · Target: faithful Rust port of Flameshot 15.0.0 (Qt6/C++, 27 047 LOC)
> Companion documents: [DESIGN.md](DESIGN.md), [PLAN.md](PLAN.md)

The Rust workspace is at the repository root; current Cargo commands and implemented
coverage are documented in the [README](../../README.md). The
[upstream README](../UPSTREAM-README.md) is historical documentation.

---

## 1. Purpose

Reimplement Flameshot in Rust, **as faithfully as possible**, with no C++ and no Qt
in the dependency graph.

"Faithfully" is not an aesthetic judgement in this project. It is defined by the six
**fidelity contracts** in §4, each of which is a test suite.

### 1.1 The C++ tree is the specification

The Qt/C++ sources under `src/` are the **normative reference for behaviour**. They are
read, quoted and transcribed — they are **never built and never executed**. There is no
reference binary, no differential test harness, and no `cmake` in this project.

Consequences, which shape everything downstream:

- Fidelity expectations are derived from source and identified in fixture metadata or
  an evidence index with `src/path/file.cpp:LINE` references. Corrected expectations
  cite a divergence ID; new Rust-specific invariants cite their design rule. Inline
  comments are only necessary when the evidence cannot be recorded clearly elsewhere.
- Snapshot baselines are produced by our own implementation and **reviewed against the
  cited source** before being committed. The review, not the file, is the contract.
- Where the original's behaviour is genuinely unknowable from source alone (floating
  point rounding in antialiasing, platform text metrics), the spec states a *rule*
  instead of a *value*, and the test asserts the rule.

## 2. Scope

### 2.1 In scope

| Area | Included |
|---|---|
| Interactive capture editor | Yes — primary deliverable |
| All 24 capture tools | Yes |
| Config file (`flameshot.ini`) | Yes — read/write compatible with existing files |
| CLI (5 subcommands) | Yes — identical surface and help text; exit codes per §5.3, with D-09 corrected |
| Keyboard shortcuts (44 configurable) | Yes |
| Screen capture (macOS, Windows, X11, Wayland) | Yes — phased, macOS first |
| Export: save, clipboard, pin, raw stdout, geometry stdout | Yes |
| Tray icon, global hotkeys, single-instance | Yes |
| Daemon + D-Bus interface | Yes — Linux phase |
| Settings GUI (4 tabs) | Yes — final phase |
| App launcher, upload history, Imgur, update checker | Yes — final phase |
| Translations (50 locales) | Yes — final phase |

### 2.2 Out of scope

- Qt, C++, and any binding layer to either. `cxx-qt` is explicitly rejected: it
  exposes `QPainter`/`QImage`/`QColor` but **no `QWidget` bindings**, so it could not
  carry the UI anyway.
- **Building or running the C++ original.** No `cmake`, no Qt toolchain, no reference
  binary, no differential testing. See §1.1.
- XQuartz or any X11 dependency on macOS.
- Bug-for-bug compatibility. Every defect catalogued in §6 is **fixed**. The port
  reproduces the original's *intent*, not its accidents.
- Wire-format compatibility of the `QDataStream` IPC payload is **best-effort**, not a
  hard contract (see F6 in §4).

### 2.3 Platform matrix

| Platform | Capture backend | Window | Clipboard | Hotkeys | Priority |
|---|---|---|---|---|---|
| macOS (arm64, x86_64; minimum validated by spike) | ScreenCaptureKit | native overlay level validated by spike | `NSPasteboard` | `global-hotkey` | **1st** |
| Windows 10/11 | Windows.Graphics.Capture | borderless top-most | standard | `global-hotkey` + `RegisterHotKey` | 2nd |
| Linux/Wayland | `xdg-desktop-portal` Screenshot | fullscreen per output | `wl-clipboard` | compositor-bound | 3rd |
| Linux/X11 | portal, falling back to direct X11 | override-redirect | X11 selection | compositor-bound | 3rd |

No platform may require a display server that is not native to it.

The first native implementation uses `SCScreenshotManager` through
`objc2-screen-capture-kit` and therefore requires macOS 14+. Capture and enumeration
preflight access; a separate explicit `request-permission` command requests Screen
Recording access. The `gui` capture uses a borderless floating native overlay on
the captured display. The synthetic `preview` remains a normal decorated window.

---

## 3. Delivery order

Per project direction: **UI and config-file compatibility first, macOS first.**
Everything else follows. See [PLAN.md](PLAN.md) for the phase breakdown.

```
Phase 1  config file parity + pure geometry logic
Phase 2  rendering core + 24 tools          (draw-call-trace verified, F3)
Phase 3  macOS capture + overlay window
Phase 4  the editor (selection, buttons, panels, text tool)
Phase 5  export paths on macOS
Phase 6  CLI parity + tray + hotkeys
Phase 7  Windows
Phase 8  Linux (X11, Wayland, daemon, D-Bus)
Phase 9  settings GUI, launcher, history, Imgur, updates, i18n
```

---

## 4. Fidelity contracts

Each contract is a test suite, not a guideline. A phase is not complete until its
contracts pass in CI.

Because there is no reference binary (§1.1), every contract is verified against
**values transcribed from the C++ source**, each carrying a file:line citation.

### F1 — Configuration compatibility

The port **must** read any `flameshot.ini` written by Flameshot 15.0.0 and produce the
same effective configuration, and **must** write files that conform to the
`QSettings::IniFormat` grammar and the `ValueHandler` encodings the C++ version expects
on read. Since the C++ version is never run (§1.1), the second half of that requirement
is discharged by transcribing the format rules, not by feeding the output back to Qt.

Specifically:

- `[General]` keys without a `/` are written into the implicit `[General]` section,
  matching `QSettings::IniFormat` semantics.
- The `buttons` key is a `QDataStream`-serialised `QVariant<QList<int>>` rendered as
  `@Variant(\0\0\0\x7f\0\0\0\vQList<int>…)`. Both decoding and encoding are required.
- `userColors` is a QSettings string list (comma-separated, with QSettings escaping),
  where the literal `picker` is a sentinel for "insert the custom colour picker here".
- Colour values use Flameshot's `#RRGGBBAA` channel order, which the original rotates
  to Qt's `#AARRGGBB` on read and back on write.
- Key sequences round-trip through the original's normalisation: `Return` is
  represented as `Enter` in the file, and the last character of a sequence is
  lower-cased on read.

**Test:** preserve untouched files byte-for-byte; after edits or migration, compare
effective values and valid canonical encoding rather than incidental whitespace or
key order. Known binary/escape conformance vectors remain byte-exact.
The corpus is assembled from: the user's own installed config, `flameshot.example.ini`,
hand-written files exercising each `ValueHandler`, deliberately broken files, and
legacy files carrying `captureActiveMonitor`. Expected parse results are written by
hand from `src/utils/confighandler.cpp:72-216` and `src/utils/valuehandler.cpp`.

The `@Variant` encoder is verified against the literal blob in
`flameshot.example.ini:4`, which is a known-good Qt-produced `QList<int>` payload and
therefore serves as a free conformance vector.

### F2 — CLI compatibility

For any `argv`, the port must produce the stdout, stderr and exit code specified by
`src/cli/commandlineparser.cpp` and `src/main.cpp`.

This includes the exact layout of `--help` for every node of the subcommand tree (the
column-width algorithm in `commandlineparser.cpp:26-76`), the exact wording of all 11
parse-error messages, and the exact wording of all 5 value-checker errors
(`main.cpp:370-429`), with the corrections listed in §6.

**Test:** snapshot tests over a fixture list of argument vectors. Every snapshot was
hand-derived from the parser source and carries its citation; `cargo insta` guards
against unreviewed drift.

### F3 — Rendering fidelity

For each of the 24 tools, the rendered output must match the **drawing program**
transcribed from the original: the same primitives, in the same order, with the same
pen, brush, blend mode and geometry.

Verification is structural rather than pixel-differential, in three layers:

1. **Draw-call trace.** `fs-render::Painter` can record its calls. Each tool has a test
   asserting the exact call sequence against the transcription of its `process()`, with
   a citation. This catches wrong order, wrong pen, wrong blend, missing primitive —
   the failure modes that matter — and is immune to antialiasing differences.
2. **Geometric assertions.** Bounding boxes, path vertices, arrowhead angles, rounded
   corner radii and the circle-counter font-shrink loop are asserted numerically.
3. **Snapshot images.** One PNG per fixture, reviewed by eye once against the source
   and then frozen. These catch regressions, not initial correctness.

Antialiasing is never asserted pixel-exactly. Where the original's visual intent
depends on it, layer 1 or 2 carries the assertion instead.

### F4 — Geometry and interaction

The three pure-logic units that already have QtTest coverage must be ported together
with their tests. The QtTest files are **transcribed, not run**: each `QCOMPARE` becomes
an `assert_eq!` with the same inputs and the same hand-written expected value, so the
original's test data becomes our conformance vectors at zero cost.

| Unit | Reference test | Cases |
|---|---|---|
| `DprScaling` | `tests/tst_dprscaling.cpp` (242 L) | `fitCrop` never enlarges; edge-based rect scaling keeps adjacent rects adjacent across 199 split points |
| `MonitorFocus` | `tests/tst_monitorfocus.cpp` (194 L) | `monitorIndexAt` on an L-shaped mixed-DPR layout; `ActiveMonitorTracker` latching |
| `ResizeHandles` | `tests/tst_resizehandles.cpp` (370 L) | all 8 handles, tolerance boundary, flipping, one-pixel rule, `stretched` mirroring |

Beyond those, the port must reproduce the documented interaction semantics: the
ordered ten-step `mousePressEvent` sequence, the 3-pixel move dead-zone, the
resize-handle tolerance of 8, the Escape cascade, and the full shortcut table (§5.4).

### F5 — Filename generation

`properScreenshotPath` must behave identically: directory → pattern, file → suffix
substitution, suffix precedence (`format` > existing > `png`), `_1`/`_2` auto-numbering
on collision, and the sanitisation `/` → `⁄` (U+2044) and `:` → `-`.

**Test:** `tests/path_option.sh` **transcribed, not run** — the script drives the C++
binary, which this project never builds. Its nine capture invocations (nonexistent directory,
PWD-relative, absolute, `..` normalisation, directory → pattern, missing suffix, `.jpg`
honoured, `_NUM` numbering) become a Rust integration test; the expected outputs are
written in the script itself and are copied across with their line citations, making it
a free set of conformance vectors in the same way as the QtTest files in F4.

### F6 — IPC compatibility (Linux phase, best-effort)

The daemon must expose D-Bus service `org.flameshot.Flameshot`, object path `/`,
interface `org.flameshot.Flameshot`, with the four `Q_NOREPLY` methods:

| Method | Signature |
|---|---|
| `captureScreen` | `()` |
| `attachScreenshotToClipboard` | `(ay)` |
| `attachTextToClipboard` | `(s, s)` |
| `attachPin` | `(ay)` |

It must also accept method calls made with an **empty interface name**, because the
original client sends `QDBusMessage::createMethodCall(service, "/", "", method)`.

Byte-compatibility of the `QDataStream` payloads is a **stretch goal**, and it is the
one area where §1.1 bites hardest: with no reference binary there is no way to exchange
a live message with upstream Flameshot, so the encoder can only be checked against the
serialisation rules transcribed from `src/core/flameshotdaemon.cpp` and against
known-good captured blobs committed as fixtures. Where a rule cannot be established
from source alone, it is not asserted.

If byte-compatibility is dropped, a versioned replacement format is acceptable provided
the service name, object path, method names and signatures stay.

---

## 5. Functional requirements

### 5.1 Capture modes

| Mode | Trigger | Behaviour |
|---|---|---|
| `GRAPHICAL_MODE` | `flameshot gui`, tray, hotkey, D-Bus `captureScreen` | interactive editor |
| `FULLSCREEN_MODE` | `flameshot full` | grab all monitors composited, no editor |
| `SCREEN_MODE` | `flameshot screen` | grab one monitor |

Monitor selection for `GRAPHICAL_MODE` with multiple displays is governed by
`monitorSelectionMode`: `0` shows a blocking monitor picker of thumbnails, `1`
("follow cursor") opens one dimmed overlay per display and arms the one under the
pointer. First click latches a display and silently discards the others. On macOS the
picker is skipped and the ordinary graphical path captures the display under the
cursor (`src/utils/screengrabber.cpp:342-359`); it does not always use monitor 0.

Selection may also be bypassed with `--region`, which takes `WxH+X+Y`, `all` (the whole
virtual desktop) or `screen<N>` (monitor *N*); see §5.3 and D-12 for the last two.

### 5.2 Export tasks

A `CaptureRequest` carries a bitmask of tasks, executed in this order:

`PRINT_GEOMETRY` → `PRINT_RAW` → `SAVE` → `COPY` → `PIN` → `UPLOAD`

- `PRINT_GEOMETRY` writes `WxH+X+Y` to stdout.
- `PRINT_RAW` writes a PNG to stdout.
- `SAVE` writes to disk, through a file dialog unless `savePathFixed`.
- `COPY` puts the image on the clipboard; `saveAfterCopy` additionally writes a file.
- `PIN` creates a floating always-on-top window with the capture.
- `UPLOAD` posts to Imgur (behind the `imgur` feature, off by default).

Implicit `SAVE` is added when: `full` has none of clipboard/path/raw; `screen` has none
of edit/clipboard/raw/path/pin; `gui` has `--accept-on-select` and nothing else.

### 5.3 CLI surface

Root options: `-v/--version`, `-h/--help`. Subcommands, in help-listing order:
`gui`, `screen`, `full`, `launcher`, `config`.

| Subcommand | Options |
|---|---|
| `gui` | `-p/--path <path>`, `-c/--clipboard`, `-d/--delay <ms>`, `--region <WxH+X+Y>`, `--last-region`, `-r/--raw`, `-g/--print-geometry`, `--pin`, `-s/--accept-on-select` |
| `screen` | `-n/--number <N>` (default `-1`), `-e/--edit`, `-c/--clipboard`, `-p/--path`, `-d/--delay`, `--region`, `-r/--raw`, `--pin` |
| `full` | `-p/--path`, `-c/--clipboard`, `-d/--delay`, `-r/--raw` |
| `launcher` | — |
| `config` | `-a/--autostart <bool>`, `-n/--notifications <bool>`, `-f/--filename <pattern>`, `-t/--trayicon <bool>`, `-s/--showhelp <bool>`, `-m/--maincolor <hex>`, `-k/--contrastcolor <hex>`, `--check` |

Short flags are scoped per subcommand, so `-n` means `--number` under `screen` and
`--notifications` under `config`; `-s` means `--accept-on-select` under `gui` and
`--showhelp` under `config`. This must be preserved.

Two options in that table are accepted by the original but inert or incomplete, and are
made to work here:

- `config -s/--showhelp <bool>` writes the `showHelp` key. The original parses and
  validates the value and then discards it (D-10).
- `--region` additionally accepts `all` and `screen<N>` under `gui`, the values the
  original's own error text and shell completions advertise (D-12). Under `screen`,
  any `screen…` region stays the `main.cpp:602-609` error, since `-n/--number` already
  selects the monitor.

Parser rules that are part of F2:

- `--x` requires more than one character after the dashes; `-x` requires exactly one.
- `--help` and `--version` are only honoured as the **last** token.
- A value-taking option without `=value` consumes the next token verbatim, even if it
  starts with a dash.
- Passing `=value` to a flag is an error.

Exit codes (`ErrCode`):

| Code | Name | Condition |
|---|---|---|
| 0 | `E_OK` | success; also `--help` and `--version` |
| 1 | `E_GENERAL` | **CLI parse failure** (fixed, D-09 — the original exits 0); `config --check` found errors; GUI mutex already held; `screen --region screen…` (D-12) |
| 2 | `E_ABORTED` | capture cancelled |
| 3 | `E_DBUSCONN` | session bus unavailable |
| 130 | `E_SIGINT` | SIGINT |
| 143 | `E_SIGTERM` | SIGTERM |

### 5.4 Configuration keys

Config file location:

| Platform | Path |
|---|---|
| Linux/BSD | `$XDG_CONFIG_HOME/flameshot/flameshot.ini` |
| macOS | `~/.config/flameshot/flameshot.ini` (Qt uses `.config` for `IniFormat`, not `Library/Preferences`) |
| Windows (portable, default) | `<exe dir>/flameshot.ini` |
| Windows (non-portable) | `%APPDATA%/flameshot/flameshot.ini` |

#### `[General]`

| Key | Type / constraint | Default | Platform |
|---|---|---|---|
| `showHelp` | bool | `true` | |
| `showSidePanelButton` | bool | `true` | |
| `showDesktopNotification` | bool | `true` | |
| `showAbortNotification` | bool | `true` | |
| `disabledTrayIcon` | bool | `false` | |
| `historyConfirmationToDelete` | bool | `true` | |
| `checkForUpdates` | bool | `true` | unless built without update checker |
| `allowMultipleGuiInstances` | bool | `false` | |
| `showMagnifier` | bool | `false` | |
| `squareMagnifier` | bool | `false` | |
| `autoCloseIdleDaemon` | bool | `false` | |
| `startupLaunch` | bool | `false` | special getter/setter |
| `showStartupLaunchMessage` | bool | `true` | |
| `showQuitPrompt` | bool | `false` | |
| `copyURLAfterUpload` | bool | `true` | |
| `copyPathAfterSave` | bool | `false` | |
| `antialiasingPinZoom` | bool | `true` | |
| `useJpgForClipboard` | bool | `false` | forced `false` on Windows |
| `useNativeFullscreen` | bool | `false` | macOS |
| `uploadWithoutConfirmation` | bool | `false` | |
| `saveAfterCopy` | bool | `false` | |
| `savePath` | existing dir | Pictures → Home → Temp | |
| `savePathFixed` | bool | `false` | |
| `saveAsFileExtension` | supported image ext | *(invalid)* | |
| `saveLastRegion` | bool | `false` | |
| `uploadHistoryMax` | int ≥ 0 | `25` | |
| `undoLimit` | int 0–999 | `100` | GUI clamps to 1–999 |
| `uiLanguage` | string | `auto` | |
| `uiColor` | colour | `#740096` | |
| `contrastUiColor` | colour | `#270032` | |
| `contrastOpacity` | int 0–255 | `190` | |
| `buttons` | `@Variant` button list | all iterable minus size±, priority-sorted | |
| `filenamePattern` | strftime pattern | `%F_%H-%M` | |
| `drawThickness` | int ≥ 1 | `3` | shared by pencil/line/arrow/selection/circle |
| `drawFontSize` | int ≥ 1 | `8` | |
| `drawCircleCounterSize` | int ≥ 1 | `1` | |
| `drawCircleCounterOutline` | bool | `true` | |
| `drawPixelateSize` | int ≥ 1 | `2` | |
| `drawRectangleSize` | int ≥ 1 | `1` | |
| `drawMarkerSize` | int ≥ 1 | `5` | |
| `drawColor` | colour | red | |
| `userColors` | colour list, 3–17 | small or large palette | |
| `ignoreUpdateToVersion` | string | `""` | |
| `keepOpenAppLauncher` | bool | `false` | |
| `fontFamily` | string | `""` | |
| `predefinedColorPaletteLarge` | bool | `false` | compile-time default |
| `copyOnDoubleClick` | bool | `false` | |
| `uploadClientSecret` | string | `313baf0c7b4d3ff` | |
| `showSelectionGeometry` | int 0–5 | `4` | 0 none, 1 TL, 2 BL, 3 TR, 4 BR, 5 centre |
| `showSelectionGeometryHideTime` | int ≥ 0 | `3000` | ms; 0 = never hide |
| `jpegQuality` | int 0–100 | `75` | |
| `reverseArrow` | bool | `false` | |
| `arrowStyle` | int 0–1 | `0` | 0 default, 1 curved |
| `insecurePixelate` | bool | `false` | |
| `ignorePrntScrForcesSnipping` | bool | `false` | Windows, no GUI |
| `captureActiveMonitor` | bool | `false` | **deprecated**, migrated |
| `monitorSelectionMode` | int 0–1 | `1` | not macOS; 0 picker, 1 follow cursor |
| `useX11LegacyScreenshot` | bool | `false` | Linux only |

Default colour palettes:

- small (10): `picker, darkRed, red, yellow, green, darkGreen, cyan, blue, magenta, darkMagenta`
- large (17): `picker, white, red, green, blue, black, darkRed, darkGreen, darkBlue, darkGray, cyan, magenta, yellow, lightGray, darkCyan, darkMagenta, darkYellow`

#### `[Shortcuts]`

44 configurable actions. Empty value means "no shortcut".

```
TYPE_PENCIL=P          TYPE_DRAWER=D            TYPE_ARROW=A
TYPE_SELECTION=S       TYPE_RECTANGLE=R         TYPE_CIRCLE=C
TYPE_MARKER=M          TYPE_MOVESELECTION=Ctrl+M
TYPE_UNDO=Ctrl+Z       TYPE_COPY=Ctrl+C         TYPE_SAVE=Ctrl+S
TYPE_ACCEPT=Return     TYPE_EXIT=Ctrl+Q         TYPE_CANCEL=Ctrl+Backspace
TYPE_PIXELATE=B        TYPE_INVERT=I            TYPE_REDO=Ctrl+Shift+Z
TYPE_TEXT=T            TYPE_TOGGLE_PANEL=Space  TYPE_GRAB_COLOR=G
TYPE_OPEN_APP=Ctrl+O                            (not macOS)
TYPE_IMAGEUPLOADER=                             (imgur builds)
TYPE_PIN=              TYPE_CIRCLECOUNT=
TYPE_SIZEINCREASE=     TYPE_SIZEDECREASE=
TYPE_RESIZE_LEFT=Shift+Left      TYPE_RESIZE_RIGHT=Shift+Right
TYPE_RESIZE_UP=Shift+Up          TYPE_RESIZE_DOWN=Shift+Down
TYPE_SYM_RESIZE_LEFT=Ctrl+Shift+Left    …RIGHT  …UP  …DOWN
TYPE_MOVE_LEFT=Left    TYPE_MOVE_RIGHT=Right
TYPE_MOVE_UP=Up        TYPE_MOVE_DOWN=Down
TYPE_SELECT_ALL=Ctrl+A
TYPE_COMMIT_CURRENT_TOOL=Ctrl+Return
TYPE_DELETE_CURRENT_TOOL=Backspace (macOS) | Delete (other)
TYPE_CLOSE_ACTIVE_PIN_WINDOW=Ctrl+Q
TAKE_SCREENSHOT=Meta+Shift+x (Win) | Ctrl+Shift+X (macOS)
SCREENSHOT_HISTORY=Alt+Shift+X (macOS, imgur)
```

Non-configurable interactions, shown in the shortcuts table as bold disabled rows:
Escape quits the capture, right click opens the colour picker, the mouse wheel changes
tool size, and left double-click copies when `copyOnDoubleClick` is set.

`setShortcut` must refuse reserved sequences (`Backspace`, `Escape`; on macOS
`Ctrl+Backspace`, `Escape`) and refuse duplicates of any explicitly-set shortcut.
`shortcut(action)` returns empty when the action relies on its implicit default but
another action has explicitly claimed that sequence.

#### Configuration error semantics

`checkForErrors` is `checkUnrecognizedSettings() && checkShortcutConflicts() && checkSemantics()` —
short-circuiting, so later checks are skipped once one fails. While the handler is in
an error state, **every read returns the fallback and every write is silently
dropped**. Error state changes only fire on transitions.

For the bugs-fixed port, malformed values produce per-key diagnostics and defaults;
valid unrelated values remain effective. Parsing and validation do not implicitly
write a user's file. Persisting a correction is an explicit operation. This supersedes
the original's global error poisoning described above (D-24).

`migrateLegacyOptions` runs on every start: if `captureActiveMonitor` exists and
`monitorSelectionMode` does not, write `monitorSelectionMode` from it and delete the
legacy key.

The config file is watched; external edits trigger a re-check and a live reload of the
settings GUI, the shortcuts table, the resolver dialog and the tray.

### 5.5 Tools

`CaptureTool::Type` numeric IDs are persisted inside the `buttons` key and **must not
be renumbered**. Note that 7 is unused.

| ID | Type | Behaviour | Resize |
|---|---|---|---|
| 0 | `PENCIL` | freehand polyline | box (stretch all points) |
| 1 | `DRAWER` | straight line, Ctrl snaps to 45° | endpoints |
| 2 | `ARROW` | line + arrowhead, 2 styles (triangle / curved notch), `reverseArrow` swaps ends | endpoints |
| 3 | `SELECTION` | hollow rectangle | box |
| 4 | `RECTANGLE` | filled rectangle, corner radius = thickness | box |
| 5 | `CIRCLE` | ellipse outline | box |
| 6 | `MARKER` | highlighter: `Multiply` blend at 0.35 opacity | endpoints |
| 8 | `MOVESELECTION` | switches the selection into move mode | — |
| 9 | `UNDO` | action | — |
| 10 | `COPY` | action: copy + close | — |
| 11 | `SAVE` | action: save + close | — |
| 12 | `EXIT` | action: close | — |
| 13 | `IMAGEUPLOADER` | action: upload (imgur feature) | — |
| 14 | `OPEN_APP` | action: open-with launcher (not macOS) | — |
| 15 | `PIXELATE` | obscure a region (two algorithms, see D-08) | box |
| 16 | `REDO` | action | — |
| 17 | `PIN` | action: pin to screen | — |
| 18 | `TEXT` | editable multiline text | — |
| 19 | `CIRCLECOUNT` | numbered bubble with optional pointer flag | end handle only |
| 20 | `SIZEINCREASE` | action | — |
| 21 | `SIZEDECREASE` | action | — |
| 22 | `INVERT` | invert colours in a region | box |
| 23 | `ACCEPT` | action: accept capture | — |
| 24 | `CANCEL` | declared, no implementation; ID reserved, not ported (X-07) | — |

Tool size is persisted per category: `TEXT` → `drawFontSize`, `RECTANGLE` →
`drawRectangleSize`, `MARKER` → `drawMarkerSize`, `PIXELATE` → `drawPixelateSize`,
`CIRCLECOUNT` → `drawCircleCounterSize`, **everything else** → `drawThickness`.
Range is 1–50.

### 5.6 Editor behaviour

Required reproductions:

Current user-approved port controls: Enter triggers image Copy; Shift+Enter inserts
a newline during text editing, and Cmd/Ctrl+Enter commits text without copying.
IME candidate confirmation and focused sidebar fields retain their own Enter handling.
The numbered stamp button must visibly contain a digit, independent of SVG font
support. Sidebar controls are grouped by active tool with a next-number preview.

- **Toolbar appearance (confirmed after preview review):** original SVG icons inside
  circular buttons, using the configured UI colour, placed along the selection edges.
  Action names and shortcuts appear in tooltips rather than persistent text buttons.
  Colour and thickness controls live in the toggled settings panel. Hide the tool ring
  until a region exists. Occupied buttons must not block input in the empty space
  between them or within the selected image.

- **Selection widget** is MARGIN larger than the logical selection on all four sides so
  corner handles fit inside it, where `MARGIN = buttonBaseSize() * 0.6 / 2` and
  `buttonBaseSize() = font lineSpacing × 2.2`. Sides are a bitmask
  (`TOP=1, BOTTOM=2, RIGHT=4, LEFT=8`, corners OR'd, `CENTER=16`). Shift resizes
  symmetrically, Ctrl preserves aspect ratio, dragging past the opposite edge flips by
  XOR-swapping the side bits.
- **Button layout** places buttons around the selection in rings, in the order
  bottom → right → top → left, growing the virtual selection by one button-extent when
  buttons remain, and falling back to stacking them inside the selection when all sides
  are blocked by screen edges.
- **Compositing**: the original screenshot is immutable; the composited image is the
  ordered application of every committed tool over it; the outside-selection region is
  dimmed with `contrastOpacity`. The *result* is reproduced, not the original's method
  of recomputing it from scratch on every change (A-01, A-02).
- **Undo/redo** stores full before/after snapshots of the object list, limited by
  `undoLimit`. Deleting a circle-counter object renumbers the later ones.
- **Hit testing** renders each object top-down into a transparent buffer and probes for
  non-zero alpha within radius 3, retried at radius 5, with a +5 handicap for text.
- **Overlays**: magnifier (10× zoom over a 17×17 pixel source), tool-size notifier
  badge (600 ms), help overlay, optional dot grid, and the `WxH+X+Y` indicator with its
  configurable corner and hide timeout.

### 5.7 Filename patterns

`filenamePattern` is a strftime-style string. The supported specifier set is the
original's whitelist, unchanged — 38 array entries at `strfparse.cpp:27-31`, of which
`Y` and `H` are duplicated, giving 36 distinct specifiers: `Y H a A b B c C d D e F g G
h I j m M n p r R S t T u U V w W x X y z Z`. Still unsupported, as upstream: `%s`,
`%P`, `%k`, `%l` and the `%E*`/`%O*` modifiers. Unknown specifiers are left untouched.

Two differences from the original, both from D-06:

- **`%%` is supported.** The original has no escape at all: `%` is not in its whitelist,
  so `%%` passes through unrecognised and reaches the filename as a literal `%%`. The
  port expands `%%` to a single `%`, which is the only way to put a `%` in a filename.
- **Expansion is positional and single-pass.** The original resolves the whitelisted
  specifiers through a fixed 100-byte `strftime` buffer and then substitutes them into
  the pattern in sorted character order, each with a whole-string replace
  (`strfparse.cpp:81-111`). A pattern with enough specifiers to overflow that buffer,
  or one where an already-substituted value contains a `%` sequence a later round then
  rewrites, produces nonsense. The port expands left to right, once, with no length
  limit.

Unknown specifiers pass through and an empty pattern selects the default. Parse `%%`
as a pair before handling an unmatched trailing `%`: `%%` becomes `%`, `%%%` becomes
`%`, and `%%%%` becomes `%%`. Discard only the unmatched trailing marker (D-04), not
the last character of a valid escape pair. These corrected cases cite D-04/D-06.

### 5.8 Daemon

The daemon exists to host the tray icon, listen for hotkeys, host pinned windows, and
**own the clipboard on X11**, where clipboard contents die with the owning process.
`autoCloseIdleDaemon` makes it exit once it has nothing left to host.

On macOS every process is its own daemon, hosting its own pins and clipboard; on Linux
and Windows only the background instance is.

---

## 6. Divergence register

**Project direction: port with the bugs already fixed.** The register below is
therefore not a set of open questions but the list of deliberate, documented
improvements. Every entry ships fixed, and every entry with a user-visible effect must
appear in `CHANGELOG-upstream-differences.md` (§9), which is a release gate.

### 6.1 Defects fixed

| ID | Original behaviour | Reference | Fix |
|---|---|---|---|
| D-01 | `BoundedInt::expected()` uses `.arg(int, int)`, so the maximum is consumed as a field width and the message reads `"number between 0 and          "` | `valuehandler.cpp:155-177` | correct two-argument formatting |
| D-02 | `UserColors::expected()` has the same defect | `valuehandler.cpp:396-478` | same |
| D-03 | `ImageLabel` tooltip has the same defect | `imagelabel.cpp:28-29` | same |
| D-04 | `FileNameHandler::parseFilename` builds its result from the raw input, discarding both the trailing-`%` chop and the empty-pattern default it just computed | `filenamehandler.cpp:32-51` | use the preprocessed value |
| D-05 | `History::save` picks the scaling axis with integer division (`h/100 >= w/250`), choosing the wrong branch for most aspect ratios | `history.cpp:33-53` | compare in floating point |
| D-06 | `strfparse` substitutes specifiers in **sorted order** rather than positionally, through a fixed 100-byte buffer, duplicating `Y`/`H` in its whitelist and never handling `%%` | `strfparse.cpp:24-113` | positional single-pass expansion, no fixed buffer, `%%` → literal `%`, whitelist de-duplicated. The supported specifier set is unchanged (§5.7) |
| D-07 | `Region::process` constructs a throwaway `QApplication` when no application object exists | `valuehandler.cpp:532-544` | removed; parsing needs no application |
| D-08 | "Secure" Pixelate depends on `std::mt19937(42)` plus `std::normal_distribution`, whose output is implementation-defined | `pixelatetool.cpp:103-224` | implement the documented algorithm with a seeded, specified PRNG (`rand_chacha` + `rand_distr::Normal`), so output is deterministic and reproducible *across platforms* — which the original is not |
| D-09 | A CLI parse failure exits with status **0** | `main.cpp:471-473, 698-700` | parse failure exits `E_GENERAL` (1) |
| D-10 | `config --showhelp <bool>` is registered and validated but never acted upon | `main.cpp:342-345, 634-696` | implemented: writes `showHelp` |
| D-11 | `--last-region` attaches a boolean checker although it takes no value, so the checker is unreachable | `main.cpp:316-318, 423` | checker removed; it is a flag |
| D-12 | `--region`'s error text and all three shell completions advertise `all` and `screen0…N`, which the parser rejects | `main.cpp:387-388`, `data/shell-completion/*` | **`all` and `screen<N>` are implemented** rather than removed from the text: `all` selects the whole virtual desktop, `screen<N>` the given monitor. `screen` remains rejected under the `screen` subcommand, as before |
| D-13 | `showSelectionGeometryHideTime` has no generated setter because the getter name was passed twice to the macro | `confighandler.h:147-149` | proper setter |
| D-14 | `DesktopFileParser` discards any `Exec` line without a `%` field code, hiding valid applications | `desktopfileparse.cpp:70-77` | accept all `Exec` lines; append the file path when no field code is present |
| D-15 | `History` encodes `type`, `deleteToken` and `filename` into one `-`-separated file name, corrupting any component containing `-` | `history.cpp:76-120` | sidecar `.json` metadata next to each thumbnail, with a one-time migration of existing entries |
| D-16 | `ImgurUploader::deleteImage` only opens a browser URL; no API call is made | `imguruploader.cpp:101-112` | call `DELETE /3/image/{deletehash}`, falling back to the browser URL on failure |
| D-17 | `showUpdateNotificationIfAvailable` compares versions with a lexicographic string compare | `flameshotdaemon.cpp:225-232` | semantic version comparison |
| D-18 | `handleReplyCheckUpdates` strips **every** `v` from the release tag | `flameshotdaemon.cpp:414-450` | strip only a single leading `v` |
| D-19 | `ImgurUploader` sends `Content-Type: application/application/x-www-form-urlencoded` | `imguruploader.cpp:77-99` | correct the doubled prefix |
| D-20 | `AbstractLogger`'s `LogFile` target is a TODO stub that silently discards output | `abstractlogger.cpp:11-13, 59-61` | implemented against the platform log directory |
| D-21 | `ScreenGrabber` composites multi-monitor X11 captures using `screens.first()->devicePixelRatio()` for every screen | `screengrabber.cpp:913-934` | use each screen's own ratio |
| D-22 | `grabFullDesktop` on macOS draws each screen at its **logical** offset onto a canvas scaled by `maxDpr`, misaligning mixed-DPI displays | `screengrabber.cpp:391-413` | scale offsets by the canvas ratio |
| D-23 | `CaptureWidget::undo`/`redo` call `drawToolsData()` twice to invalidate both regions (marked FIXME in-source) | `capturewidget.cpp:2192-2222` | single re-composite with an explicit dirty-region union |

**D-24 — Configuration error isolation.** The original globally substitutes defaults
and suppresses writes after any invalid setting (`src/utils/confighandler.cpp:526-554`).
The port reports per-key errors and applies defaults only to invalid fields; unknown
keys survive round trips. Read-only parsing never migrates or rewrites a user's file
on disk. Migration and persistence are explicit operations.

**D-25 — Independent crop clamping.** In `src/utils/dprscaling.cpp:19-22`, exceeding
either size budget replaces both dimensions, which can enlarge the other dimension
when the input aspect ratio differs. Clamp width and height independently to their
respective budgets. Existing matching-aspect results remain unchanged. Verify that
neither output dimension exceeds its corresponding input for arbitrary valid sizes.

### 6.2 Dead code — not ported

| ID | Item | Reference | Why |
|---|---|---|---|
| X-01 | `WaylandUtils::waylandDetected()` — non-void function with no `return`; not in any build file | `waylandutils.cpp:5` | undefined behaviour; `DesktopInfo` is the real implementation |
| X-02 | `ScreenGrabber::logicalDesktopGeometry()` | `screengrabber.h:49` | declared, never defined |
| X-03 | Wayland branch of `ScreenGrabber::screenGeometry` | `screengrabber.cpp:426-429` | subtracts `QPoint(0,0)`; a no-op |
| X-04 | `CaptureToolObjects::m_imageCache` | `capturetoolobjects.cpp:91` | cleared at the top of every lookup; never serves a hit |
| X-05 | `CaptureRequest::m_pinWindowGeometry` | `capturerequest.cpp:70-74` | written, never read |
| X-06 | `CaptureTool::setCapture(QPixmap)` | `capturetool.h:95` | marked "TODO unused"; no implementation calls it |
| X-07 | `TYPE_CANCEL` tool | `capturetool.h:55`, `toolfactory.cpp` | enum value with no factory entry; the shortcut is handled directly by the editor |
| X-08 | `QGraphicsOpacityEffect` include in `PinWidget`; `QGraphicsBlurEffect` includes in `InvertTool` | `pinwidget.cpp:11`, `inverttool.cpp:7-9` | never instantiated |
| X-09 | `CaptureTool::Request::REQ_SHOW_COLOR_PICKER` | `capturewidget.cpp:1617` | dispatch case is empty |
| X-10 | `QPainter::save`/`restore` guard predicate in `paintEvent` | `capturewidget.cpp:781-789` | a performance hack around Qt's state stack; irrelevant with an explicit state struct |
| X-11 | `reinitializeAsQApplication` | `main.cpp:207-215` | marked "TODO find a way so we don't have to do this"; we simply do not open a display connection until needed |

### 6.3 Intentional architectural improvements

These change internal structure, not observable behaviour.

| ID | Original | Port |
|---|---|---|
| A-01 | Object-selection decoration is baked into the composited pixmap, forcing a full re-composite when the selection changes | drawn as a separate overlay pass |
| A-02 | Every committed tool is re-applied to the whole image on every change (`// TODO` acknowledges the cost) | per-object caching keyed by a revision counter |
| A-03 | Three parallel tool registries (`ToolFactory::CreateTool`, `iterableButtonTypes`, `buttonTypeOrder`) that must be kept in sync by hand, with a comment warning about it | one `TOOLS` table |
| A-04 | Tool → editor communication via a `requestAction(Request)` signal | `-> Vec<ToolAction>` return values |
| A-05 | Three nested `QEventLoop`s on the capture path | explicit `AppState` machine |
| A-06 | 25 inline Qt stylesheets | one typed `Theme` struct |

---

## 7. Non-functional requirements

| Requirement | Target |
|---|---|
| Cold start to visible overlay (`flameshot gui`) | ≤ 300 ms on an M-series Mac with one 4K display |
| Editor frame time while drawing | ≤ 8 ms at 4K; A-01 and A-02 are how the budget is met |
| Binary size | ≤ 40 MB stripped, excluding translations |
| Memory while idle in daemon mode | ≤ 60 MB |
| MSRV | latest stable minus two releases |
| Unsafe code | confined to `fs-platform`; `#![forbid(unsafe_code)]` elsewhere |
| Licence | GPL-3.0-or-later, matching the original; `SPDX-License-Identifier` on every file |

Every figure above is an **absolute** budget, measured on our own build. The original is
never built or run (§1.1), so there is no upstream baseline to compare against and no
"at least as fast as Flameshot 15.0.0" claim is made anywhere in this project.

---

## 8. Acceptance criteria

There is no reference binary and no differential harness (§1.1), so "no regressions
against the original" is not a statement this project can measure. Fidelity is carried
instead by **citations and their review**: an expected value without a citation, or a
snapshot accepted without reading the source it claims to match, is a defect of exactly
the same weight as a failing test.

A phase ships when all seven hold.

| # | Criterion | Evidence |
|---|---|---|
| 1 | Every §4 contract in the phase's scope passes in CI, on **every platform in scope for that phase** per §2.3 — not only on the developer's machine | green CI job per platform target |
| 2 | Fidelity fixtures have source references; corrected/new behaviour cites the applicable divergence or design rule | fixture metadata or an evidence index links tests to their source/rule; implementation-mirroring assertions alone are not fidelity evidence |
| 3 | Every divergence from the original the phase introduces is added to §6 **before** merge, with ID, original behaviour, reference and fix | §6 diff in the same pull request. "Discovered late, document later" is not available |
| 4 | New or regenerated snapshot baselines have been **read against the cited source**, not merely accepted | the review states, per baseline, which citation it was checked against; a bare `cargo insta accept` is a blocker |
| 5 | `cargo clippy --all-targets --all-features -- -D warnings` and `cargo fmt --check` are clean | CI |
| 6 | The user-facing changelog (§9) lists every §6 entry that became **observable** in this phase | `CHANGELOG-upstream-differences.md` diff in the same pull request |
| 7 | Where §1.1 permits a *rule* instead of a *value* (antialiasing, platform text metrics), the rule is written into this spec and the test asserts the rule | spec diff; a test that pins an unknowable value instead is a blocker |

Criteria 2, 4 and 7 are the substitutes for differential testing. Criteria 3 and 6 are
what keep §6 and the changelog from drifting out of date, which is the failure mode a
bug-fixing port is most exposed to.

Explicitly **not** acceptance criteria, so that nobody adds them later:

- pixel-exact antialiasing agreement (ruled out by §4 F3);
- byte-identical `QDataStream` IPC payloads (stretch goal only, §4 F6);
- any comparison, functional or performance, against a running Flameshot 15.0.0.

---

## 9. Upstream difference log

The port ships the §6 fixes rather than reproducing the defects (§2.2), so in a number
of places it behaves *differently from* — generally better than — upstream Flameshot
15.0.0. A user migrating from upstream will meet those differences without having read
this specification, and a few of them change output they may have scripted against
(filenames, CLI exit codes, history metadata). The differences must therefore be
discoverable outside this document.

`docs/CHANGELOG-upstream-differences.md` is that record, and maintaining it is a
**release gate**: no release is cut while any §6 entry observable in a shipped phase
lacks a row, and the same obligation applies per phase as §8 criterion 6.

It carries one row per §6 entry with a user-visible effect: all of §6.1, plus the §6.2
entries whose removal a user could notice. §6.3 is internal restructuring by definition
and is omitted, as is any §6.2 entry invisible from outside — omitted outright, not
listed as "no user impact". A §6.3 entry only earns a row if it turns out to change
something observable, at which point it is also no longer a §6.3 entry.

Required columns:

| Column | Content |
|---|---|
| ID | the §6 identifier verbatim (`D-09`, `D-15`, `D-22`…), so the two documents stay joinable in both directions |
| Area | the user-facing area touched: CLI, config, filenames, rendering, capture, history, upload, updates, daemon |
| What changed for the user | one or two sentences in the user's own terms — the old symptom, then the new behaviour. No source identifiers, no Qt type names, no internal jargon |
| Upstream reference | the `src/path.cpp:LINE` citation copied from §6, so a sceptical reader can check the original themselves |

Rows are ordered by area, then by ID. The file is written for users, not maintainers:
§6 explains *why* a thing changed, this document states *what* a user will see change.
