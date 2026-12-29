# Flameshot-rs — Implementation plan

> Status: implementation roadmap · Companions: [SPEC.md](SPEC.md), [DESIGN.md](DESIGN.md)
> Delivery order: macOS capture editor and config file first; Windows, then Linux;
> settings, auxiliary applications and translations last.

## 1. Delivery rules and decisions

The Rust workspace now lives at the repository root: `Cargo.toml`, `Cargo.lock`,
`crates/`, `scripts/` and `tests/vectors/`. Run Cargo and helper scripts from that
root, following the [README](../../README.md). The package and executable are still
named `flameshot-rs`. The [Legacy audit](../../LEGACY-AUDIT.md) is also at the root;
the former upstream README is archived at [docs/UPSTREAM-README.md](../UPSTREAM-README.md).

Legacy audit/pruning requested by the user supersedes previous instructions to keep
the entire C++ reference tree untouched. Audit every C++ header/implementation and
Qt UI form, record precise outstanding behavior against current Rust code, and remove
only covered/dead/Qt-only files. Pin historical citations to
`e71d5ed161fd9d1546688f9cfacc8811e1429841`. Keep shared assets/licences and pending-feature
references; disable legacy CI jobs so a deliberately incomplete corpus is not built.
The audit manifest and checker enforce exhaustive coverage and deletion consistency.

User workflow update: after finishing an implementation and its required checks,
commit and push the reviewed task changes to `origin/feat/rust-port`. This explicit
standing authorisation supersedes this roadmap's earlier no-commit default for this
port. The integrator remains the only writer of commits/pushes, excludes unrelated
user work and reports failures rather than claiming publication succeeded.

Current UX iteration: Enter performs Copy; while composing text, Shift+Enter inserts
a newline and Cmd/Ctrl+Enter keeps commit-only behavior. Respect IME composition and
focused sidebar inputs. Make the numbered-stamp button visibly show a digit even
when SVG text rendering is unavailable; polish the sidebar with a tool header,
grouped controls, preset colours, next-number preview and compact keyboard hints.

### Wave B: image-backed editing

Interaction update: blur must preview while dragging, via a bounded latest-request
background worker instead of CPU filtering on each UI event. Keep cancellation and
generation checks so stale results cannot appear in a new gesture. Final effects and
export retain full resolution. A single blur tool offers Gaussian blur and Pixelate,
with mode recorded in each annotation. Text input becomes transparent and frameless
on the image. Space toggles a left overlay sidebar with tool-specific controls and
independent size values; text entry retains Space for typing. The sidebar must never
resize or move the screenshot canvas.

Next requested tool: editable multiline text (`T`). Separate owners implement the
cosmic-text raster/export/blur-order support and inline egui editing. The integrator
connects cached committed rasters to the same exported text, adds dependencies and
verifies cache and clipboard/PNG consistency. Text drafting does not rerasterize the
whole capture. Commit is one history action, Escape cancels the draft, text shortcuts
take priority over capture shortcuts, and Copy/Save buttons flush nonempty drafts.

Requested next tools: image clipboard first, Gaussian blur second, incremental number
stamps third. Native clipboard accepts validated straight RGBA and writes via arboard
on macOS without clearing pasteboard ownership on local handle drop. UI queues Cmd+C
and closes capture only after successful export/write. Blur is committed on mouse
release and cached per unchanged annotation prefix; earlier annotations affect it,
later ones render above it. Number stamps derive the next value from document state,
with shared raster generation for display and export. Automated tests never replace
the user's clipboard. Default colour/size controls affect new effects; full upstream
counter-pointer and separate per-tool persisted settings remain later parity work.

User accepted the preceding fluidity improvements and stopped further latency tuning.
Removed the optional presentation-mode experiment and diagnostic timing logs; retain
default vsync, static screenshot textures, vector interaction and optimised builds.

Residual move latency investigation: event processing uses the latest pointer before
paint and movement remains relative to the original rectangle. eframe 0.38 already
defaults to low-latency presentation (AutoVsync, desired latency 1); setting those
again would not be a fix. Keep event-driven repainting and vsync. Compare against
optimised builds: the bundle builder now uses `--release`, and dev builds optimise
dependencies. A regression test checks multiple movement events and release in their
respective frames without cumulative delta. Native motion-to-photon latency remains
unmeasured; do not claim parity with upstream from these tests.

Interaction feedback: large captured images lagged while drawing. Keep capture
textures immutable across selection and annotation edits, draw document annotations
through the existing egui vector path, and defer full-resolution tiny-skia composition
until export. There is one post-input refresh per frame. Only base-image upload or
a backend texture-limit change can rebuild screenshot textures. Regression tests
assert zero image texture updates during gestures, immediate current-endpoint shapes,
and correct current-document export after undo/redo/clear. This deliberately separates
interactive and export rasterizers; pixel-identical antialiasing is not claimed.

Retina crash regression: a 3600×2338 capture was uploaded in the app-construction
callback while egui still advertised its default 2048 texture limit. Prepare CPU
pixels there, but upload during the first UI frame after backend input has supplied
limits; eframe keeps the window hidden until that frame is painted. Tile images
exceeding the actual texture limit rather than downsampling exports. Cache invalidation
includes texture-limit changes, and tile updates must obey the limit as well.

User-verified capture works, but a decorated editor was rejected as unlike Flameshot.
The next correction makes `gui` a borderless floating overlay on the captured
display's full native frame (including menu bar/Dock), above ordinary tiled windows,
without switching to a fullscreen Space. Carry the display ID with the capture and
resolve it to the matching NSScreen rather than guessing from display index. Remove
headings, help controls and layout padding from capture mode; retain the synthetic
`preview` window. Native window setup and canvas/input work have disjoint owners.
Temporarily lower the overlay for native save dialogs and restore it on cancellation.

Permission feedback: launching with `cargo run` did not present a distinct app entry
for the user. Added the bundle helper (now `scripts/bundle-macos.py`) to build and ad-hoc sign a
development `Flameshot Rust.app` with bundle ID `dev.mniak.flameshot-rs`. Bundle build,
signature verification and plist lint passed. No permission request was executed by
the agent. Launch through `open`, enable the bundle in Privacy settings (or add with
the available + control), and retain the same launch identity for capture. Ad-hoc
rebuilds can invalidate grants; a bundle ID alone does not guarantee TCC persistence.

After the circular-toolbar checkpoint was committed and pushed, three disjoint
workers start `fs-platform` (native macOS capture), `fs-render` (tiny-skia composition
and PNG encoding) and `fs-ui` (image-backed canvas and save interaction). The
integrator owns CLI, Cargo manifests/lockfile and documentation. The shared image
contract is width/height plus straight-alpha RGBA pixels; renderer entrypoints
validate lengths, dimensions and allocation limits before converting to premultiplied
storage. Native capture runs only on an explicit `gui` invocation, before editor
creation, and never during automated verification.

Use direct `objc2-screen-capture-kit` bindings for this slice: the inspected
`screencapturekit` 12.0.2 package builds a Swift bridge, while direct bindings keep
first-party integration in Rust. macOS 14 screenshot APIs need runtime availability
checks and actionable permission errors. A decorated image editor is the first
integration target; it does not close fullscreen-overlay or mixed-monitor focus gates.

The earlier commit/push authorisation publishes the accepted toolbar checkpoint.
New Wave B implementation remains uncommitted pending the next review.

The joined Rust workspace passes 93 tests, including CoreGraphics conversion of
artificial BGRA/grayscale buffers with padded rows, alpha and colour-space conversion,
renderer PNG round trips and image-editor headless gestures. This does not establish
live ScreenCaptureKit, TCC prompt or native save-dialog success. Each decoded RGBA
buffer is limited to 256 MiB; simultaneous base/composite/texture allocations require
additional memory and this limit is not a process-memory budget.
Workspace Clippy with warnings denied and formatting checks also pass. The next
acceptance step is an explicit manual `request-permission`, `monitors`, then `gui`
run, checking upright colours, selected pixel dimensions and saved output. Following
that, proceed to native fullscreen placement, clipboard and remaining tool parity.

### Execution kickoff

UI direction confirmed after preview review: use the original SVG tool icons inside
circular theme-coloured buttons along the selection perimeter. Place tools in the
original bottom/right/top/left order, falling back inside when screen edges leave
no room. Keep colour/thickness controls in a toggled settings panel. A rectangular
text-button toolbar is not the target design. Each occupied button/panel has its own
hit region so empty space inside the surrounding ring remains drawable.

Implementation starts on `feat/rust-port`. The first delivery is a tested foundation
and an eframe editor preview, not a claim that all nine release phases are complete.
The integrator owns workspace manifests, crate roots and the shared lockfile.

For this initial uncommitted delivery, workers use the shared working tree with
exclusive crate ownership rather than worktrees: WP-01 owns `fs-core`, WP-02 owns
`fs-config`, and the preview worker owns `fs-ui`. This explicitly overrides §2.4 for
the kickoff only and avoids distributing an evolving uncommitted baseline. No worker
edits another worker's files or workspace manifests. Later waves use isolated worktrees
once a stable baseline can be distributed. Each worker supplies its own test evidence;
the integrator runs workspace tests, formatting and Clippy after the join.

The config parser starts independently of geometry. The eframe preview uses a
synthetic canvas while native capture is developed separately; it must identify that
mode clearly. Building Rust is permitted; the installed Flameshot and C++ reference
remain unexecuted. Native capture and GUI interaction gates require separate evidence.

Implement the bugs-fixed port described by SPEC, using `eframe`/`egui`, `tiny-skia`,
`cosmic-text`/`fontdb` and `resvg`/`usvg`. Use the proposed native platform crates
behind capability interfaces. Dependency versions, feature combinations, Rust toolchain
requirements and supported OS versions are outputs of validation, not promises made
by the version table in DESIGN. No Qt or C++ belongs in the port's dependency graph.

The legacy `src/`, original QtTest/shell tests, example configuration and assets are
reference material, subject to the audit/pruning rules above. Original test sources
resolve at the pinned historical revision; `tests/vectors/` contains current Rust
evidence. Never build the C++ tree, run its QtTest suites or shell tests, or launch an
installed Flameshot binary. All executable verification is of the Rust implementation,
including small Rust-only native feasibility probes. Reading a script is not permission
to execute it. This roadmap itself requires no build or application launch.

SPEC's correction register (including D-24/D-25 discovered during kickoff) defines
initial acceptance requirements, not a later cleanup
milestone. New discoveries require a specification decision before implementation is
accepted. A source citation establishes the original behaviour; a corrected expected
result must also cite the applicable SPEC divergence ID. Do not call a new Rust
snapshot proof that an upstream defect has been fixed.

Kickoff WP-01 implementation now provides geometry, DPR mapping, monitor latching and
resize handles, with 32 source-derived and edge-case tests passing independently via
Rust. Native window feasibility, full F1 compatibility and all later release gates
remain open until their required evidence is recorded.

WP-02's initial codec now passes ten Rust integration cases for INI round trips,
legacy button IDs, defaults and local diagnostics. Full colour/shortcut semantics,
filesystem-dependent defaults and watcher/persistence integration are still open.
The preview is a separate development slice: its temporary egui painter does not
close the production tiny-skia render gate. The next native package must still prove
screen capture, permissions, focus and monitor placement on macOS.

The preview owns a temporary egui-coordinate document model. Before production
renderer integration, migrate it to the shared geometry/document contracts rather
than maintaining parallel production models. UI gesture tests remain regression
coverage for that migration. Synthetic preview checks cannot close WP-03/WP-11.

Kickoff integration evidence: `cargo test --workspace --locked` passed 58 tests
(32 core, 10 config, 9 preview, 7 development CLI); workspace Clippy with warnings
denied and formatting checks passed. Tests exercise egui headlessly; no native GUI
was launched and no screen-capture permission was requested. A macOS Rust-only CI
workflow is included at `.github/workflows/rust-port.yml`.

The nine release phases below follow SPEC §3. An early macOS feasibility spike is a
dependency gate ahead of substantial renderer/tool investment, not an extra release
phase. Phase 2 supplies tool models and action descriptions; the editor, export, shell
and auxiliary phases supply their corresponding runtime capabilities.

### 1.1 Companion-document reconciliation

The following review findings govern interface freeze. The companion documents now
incorporate the corrections for monitor selection, accumulated-image input, opacity,
text-layout validation, blur assumptions, filename escapes and configuration parity.
The evidence column records the issues found during review; unresolved spike outputs
still require validation before freezing the affected interface or acceptance rule.

| Item | Evidence or conflict | Planning decision / required resolution |
|---|---|---|
| macOS overlay policy | SPEC §5.1 retains the single-window path; DESIGN §3.7 claims per-monitor overlays on macOS match upstream. `src/core/flameshot.cpp:189-215` explicitly excludes macOS from that session. | Start with SPEC's macOS policy. Exercise extra viewports in a feasibility probe, but adding follow-cursor multi-overlay behaviour on macOS requires an approved scope change. Full-desktop capture and explicit region handling remain separate requirements. |
| Compositor input | DESIGN §3.7's pipeline passes the immutable original to every tool. `src/widgets/capture/capturewidget.cpp:2051-2087` instead passes the current accumulated image. Invert reads that input at `src/tools/invert/inverttool.cpp:53-65`. | Keep the base capture immutable, but give image-dependent operations a read-only pre-operation composite. Cache invalidation must include changes to preceding objects. Freeze this contract before tool workers start. |
| Alpha fixture | DESIGN §3.4 says a translucent Marker stroke makes an opaque screenshot expose the premultiplied inversion problem. | A correctly composited translucent stroke over opaque pixels remains opaque. Test that invariant separately from genuinely translucent image fixtures; do not manufacture an alpha reduction in the screenshot path. |
| Text metrics | DESIGN §3.7 claims common outer measurements prevent preview/export drift; egui and cosmic-text still have different layout engines. DESIGN Q9 also asks for exact agreement on platform fonts without a runnable reference. | Require a Rust text-layout/IME spike, controlled-font fixtures and explicit metric tolerances. Sharing a bounding rectangle alone is insufficient. No claim of exact Qt font metrics without supporting evidence. |
| Blur | DESIGN §3.4 and Q10 assert a particular Qt blur kernel. `src/tools/pixelate/pixelatetool.cpp:80-93` establishes two scene renders at radii 10 and 12, not the kernel's implementation. | Preserve that operation structure. Specify and review the Rust kernel, edge handling and tolerance as a rule; do not claim the application source proves a three-pass box algorithm. |
| Path test count | SPEC F5 and DESIGN §5.3 say eight cases. `tests/path_option.sh:16-50` has nine capture invocations, including the final collision without a suffix. | Transcribe all nine scenarios. The script gives human-readable intentions, not a complete machine-asserted oracle; derive exact paths and errors from the saver, filename handler and CLI sources. |
| Filename escaping | SPEC D-04 restores trailing-percent preprocessing, while D-06 adds `%%`. Blind stripping would defeat a final escape pair. | SPEC §5.7 resolves this: parse pairs first, discard only an unmatched trailing marker, and use the default for empty input. Include all-percent fixtures citing D-04/D-06. |
| Configuration byte parity | SPEC F1 combines byte-for-byte round trips with migration and writes; arbitrary INI whitespace/order is distinct from effective-value compatibility. | Explicitly distinguish untouched-file preservation, known binary/escape vectors and canonical writes after edits or migration. Agree on the F1 corpus's byte expectations before the codec is accepted. |
| Version/platform claims | SPEC §2.3 and DESIGN §2.1 contain platform minimums and crate versions not validated here. | Record actual API availability, dependency resolution and tested deployment targets in the spike report; do not publish an unverified minimum or compatibility guarantee. |

## 2. Parallel-agent operating model

### 2.1 One architect/integrator, three or four workers

One architect/integrator owns the architecture, integration worktree, dependency graph,
interface contracts, gate decisions and shared manifests. Run **three concurrent
implementation workers by default, four when there is a genuinely independent package**.
The integrator is an additional coordination role; if only four agents are available
in total, use one integrator and three workers. Avoid a queue of unreviewed deliveries
by integrating small completed slices before starting more packages.

Each work package (WP) gets its own worktree and a named owner. Multiple packages may
belong to the same Cargo crate but must own disjoint files. A worker can move to a new
package only after handing off or explicitly releasing the previous ownership lease.
Do not let two workers edit different functions in the same file. The editor state
machine has one owner throughout phases 4–9; satellites send typed events or commands
to it rather than changing its transitions.

The current root workspace contains `crates/fs-{app,config,core,platform,render,ui}/`,
helper scripts in `scripts/` and the evidence index in `tests/vectors/`, matching
DESIGN §3. All owned Rust paths below are relative to the repository root. The
catalogue also proposes future modules and crates; it is not an inventory of existing
files. Historical source-reference paths are relative to the root at the pinned base
revision.

### 2.2 Interface freeze before fan-out

WP-00 publishes a small, compiling skeleton and contract revision before workers
depend on it. Freeze these boundaries, using minimal Rust stubs and fake adapters:

- Half-open rectangles, explicit inclusive-edge conversion, logical versus physical
  coordinates, per-monitor origin/DPR and captured-image scale. A full-desktop image
  needs enough mapping metadata to recover each monitor's crop; one ambiguous `dpr`
  field is not sufficient by itself.
- Pixel storage/channel order, premultiplication, colour space, image ownership and
  conversion at capture, renderer, texture, codec and clipboard boundaries.
- `ToolType` persisted numeric IDs, immutable configuration snapshots, shortcut
  representation, capture requests, ordered export tasks and typed failure/cancel
  outcomes. Reserve ID 7 and the unimplemented CANCEL ID; do not renumber tools.
- Renderer operations and trace schema, pen defaults, clip/fill rules, text measurement
  results, and an explicit source image for image-dependent effects.
- Tool lifecycle, action return values, clone/snapshot semantics, immutable document
  values and document revision. Keep concrete tool implementations out of `fs-core`
  and avoid a `fs-core` → `fs-tools` dependency cycle.
- Platform capabilities, asynchronous completion/cancellation, main-thread-only window
  operations, native handle lifetimes, permission states and clipboard ownership.
- Editor inputs, render-facing view model, satellite commands, focus routing and export
  completion events. Shell-level `AppState` and editor-local `EditorState` have separate
  named owners and one event boundary.

Use `fs-core` for pure data and geometry, `fs-render` for raster/text/image operations,
`fs-tools` for tool behaviour, `fs-platform` for native integration, and `fs-ui` for
editor presentation and coordination. No native window or egui type leaks into the
pure data model. Confine first-party unsafe code to `fs-platform`.

Freeze only enough API for the next wave. A worker discovering a mismatch sends an
API change request containing: contract revision, affected symbol and consumers,
source/SPEC evidence, proposed signature and semantics, migration impact, and new
verification. The integrator approves or rejects it, edits shared interfaces once,
and distributes a new baseline patch. Workers do not introduce private substitutes
for a shared type or silently widen their file ownership.

### 2.3 File ownership and shared-file rules

WP-00 exclusively owns every Cargo manifest, `Cargo.lock`, toolchain/CI configuration,
shared crate roots (`src/lib.rs`, `src/main.rs`), shared `mod.rs` registration files,
`fs-tools/src/registry.rs`, `fs-tools/src/api.rs`, `fs-platform/src/api.rs`,
`fs-ui/src/contracts.rs`, and shared fixture/review schemas. Other packages submit
requested dependencies, module registrations and registry descriptors in their handoff;
the integrator applies them. Nested directories in the catalogue exclude these shared
files. Predeclare module skeletons so workers can test without editing crate roots.

Each worker owns its package's Rust tests under `crates/<crate>/tests/wp-NN/` and
fixtures under `tests/vectors/wp-NN/`, in addition to the listed implementation paths.
WP-00 wires test entrypoints; no worker rewrites another package's golden files.
`docs/rust-port/decisions/`, package briefs, review records and
`docs/CHANGELOG-upstream-differences.md` are integrator-owned future documentation;
workers supply evidence and proposed rows. Existing reference files remain read-only.

### 2.4 Worktrees and integration without commits

Never commit or push unless the user explicitly authorises that action. A worktree
created from Git HEAD does **not** contain another worktree's uncommitted files. This
matters immediately: the companion documents and future skeleton may be uncommitted.

1. The integrator inventories tracked modifications and untracked files, records the
   common Git base and publishes a reviewed baseline patch plus an explicit file list
   for any untracked additions needed by workers. Give the bundle a revision and
   content checksums. Include the current docs and contracts.
2. Create each package worktree at the common base, apply that baseline bundle and
   verify its checksums. Record the resulting baseline contents; they are not the
   worker's contribution. Use detached worktrees if no branch is needed.
3. A delivery is a patch **relative to the supplied baseline**, an explicit list of
   added/deleted files, and test/review evidence. Include new files and binary fixture
   content; a plain tracked-file `git diff` can omit untracked work. Do not send a diff
   against HEAD containing every other package's inherited changes.
4. The integrator checks ownership and baseline revision, reviews source citations,
   applies the delivery to a staging copy of the current integration tree, then runs
   the affected Rust checks. Resolve conflicting shared API requests centrally. Once
   accepted, apply the reviewed patch to the integration worktree and issue the next
   baseline to dependent workers.
5. Preserve unrelated user changes and worker worktrees until the delivery is verified.
   Do not reset or overwrite files to resolve a conflict. Record accepted patch IDs,
   file hashes and gate results even when the entire integration remains uncommitted.

There are no commits to cherry-pick in this default workflow. If commits are later
authorised, the integrator can agree on a different handoff mechanism explicitly.

### 2.5 Worker brief and return template

```text
Package / role / owner:
Worktree / common Git base / baseline bundle revision:
Goal and phase gate:
Owned files and fixture namespace:
Read-only dependencies and frozen contract revision:
Source references and SPEC contracts / D-IDs:
Required cases, properties and review artefacts:
Allowed Rust checks and required native test environment:
Out-of-scope files / shared edits to request:
Stop conditions and API questions:

Return: patch relative to baseline; added/deleted file list; checks run and results;
source-to-test mapping; snapshot review status; unresolved limitations;
requested shared-file edits; changelog rows; next dependency unblocked.
```

Comments are added only when necessary. Put citations, assumptions, correction IDs
and reviewer records in fixture metadata where possible rather than adding repetitive
code comments. Required licence notices remain necessary file metadata.

## 3. Work-package catalogue

Sizes are relative effort/risk, not elapsed-time promises: **S** narrow adapter or
transcription; **M** several cohesive modules; **L** substantial subsystem; **XL**
integration-heavy work delivered in reviewed slices. A dependency means an accepted
contract or delivery is needed; phase gates below specify when a working implementation
is mandatory. Reference groups R1–R9 are expanded in §3.1.

| ID | Role and deliverable | Owned implementation paths relative to repository root (including planned additions) | Dependencies | Size | References |
|---|---|---|---|---|---|
| WP-00 | Architect/integrator: skeleton, contracts, shared wiring, dependency/feature policy, gate and difference records | Shared files listed in §2.3; `crates/fs-core/src/model/`; `crates/fs-app/src/bootstrap/`; `xtask/src/review/` | None | L, ongoing | R1–R9 |
| WP-01 | Geometry specialist: rectangles, scaling, focus, resize handles, request data validation | `crates/fs-core/src/{geometry,dpr,monitor_focus,resize_handles,request}.rs` | WP-00 | M | R1 |
| WP-02 | Config specialist: QSettings subset, handlers, shortcuts, migration, error state, watcher | `crates/fs-config/src/{qsettings,handlers,store,shortcuts,watch}/` | WP-00; WP-01 geometry contract | L | R2 |
| WP-03 | macOS specialist: early feasibility probe and platform decision report | `crates/fs-platform/examples/macos_probe.rs`; `crates/fs-platform/src/macos/probe/` | WP-00 | M, time-boxed | R5 |
| WP-04 | Raster specialist: painter, trace sink, paths, images, clipping, pixel conversion | `crates/fs-render/src/{painter,trace,path,image,clip}/` | WP-00, WP-01; macOS go/no-go for full investment | L | R3 |
| WP-05 | Text specialist: cosmic-text shaping/metrics; early egui editing/IME probe | `crates/fs-render/src/text/`; `crates/fs-ui/examples/text_probe.rs` | WP-00, WP-01; WP-04 image contract | L | R3, R4 |
| WP-06 | Effects/assets specialist: inversion, specified blur/shadows, SVG cache and colour helpers | `crates/fs-render/src/{effects,icons,color}/` | WP-04 | M | R3; `data/img/` |
| WP-07 | Tool-model specialist: shared path/two-point/action behaviour, document snapshots and undo | `crates/fs-tools/src/{base,document,history}/` | WP-00, WP-01, WP-02 contracts, WP-04 | M | R3, R4 |
| WP-08 | Drawing-tool worker: pencil, line, arrow, selection, filled rectangle, circle, marker | `crates/fs-tools/src/drawing/` | WP-07, WP-04 | L | R3 |
| WP-09 | Effects-tool worker: pixelate, invert, hit masks and corrected deterministic effect vectors | `crates/fs-tools/src/effect_tools/` | WP-07, WP-06 | M | R3; D-08 |
| WP-10 | Text/counter-tool worker: text model, counter geometry and layout, action tools | `crates/fs-tools/src/{text_counter,actions}/` | WP-07, WP-05 | L | R3; action tool paths in R6/R7/R9 |
| WP-11 | macOS specialist: production capture, permissions, screen mapping, overlay native bridge | `crates/fs-platform/src/macos/{capture,permission,window,screens}.rs` | WP-03 go, WP-01, WP-02 | L | R5; D-22 |
| WP-12 | **Single editor owner**: input/selection state machine, session, composition cache and hit testing | `crates/fs-ui/src/{editor,session,canvas}/` | WP-07, WP-04; WP-08–WP-11 for completion | XL | R4; D-23, A-01/A-02 |
| WP-13 | Editor satellite worker: button placement, panel/layers, colour picker, magnifier, geometry/help/size overlays, theme | `crates/fs-ui/src/{chrome,theme}/` | WP-01, WP-02, WP-05, WP-06; WP-12 event contract | L | R4 |
| WP-14 | Text UI worker: inline editor and text configuration panel, focus/IME adapter | `crates/fs-ui/src/inline_text/` | WP-05, WP-10; WP-12 focus contract | M | R3, R4 |
| WP-15 | Export specialist: filename expansion, encoding, task order, save/raw/geometry orchestration | `crates/fs-core/src/filename/`; `crates/fs-app/src/export/` | WP-01, WP-02, WP-04; WP-12 result contract | L | R6; D-04/D-06 |
| WP-16 | Export/platform worker: macOS pasteboard, dialogs, notifications and pin window | `crates/fs-platform/src/macos/{clipboard,dialogs,notifications}.rs`; `crates/fs-ui/src/pin/` | WP-11, WP-15 interfaces, WP-04 | M | R6 |
| WP-17 | CLI specialist: parser/help/errors and request/config command translation | `crates/fs-cli/src/{parser,help,commands}/` | WP-00, WP-01, WP-02 | M | R7; D-07/D-09–D-12 |
| WP-18 | Shell owner: app lifecycle, tray/hotkeys, instance routing, logging and macOS bundle | `crates/fs-app/src/{lifecycle,shell,logging}/`; `crates/fs-platform/src/macos/{tray,hotkeys,instance,autostart}.rs`; `packaging/macos/` | WP-11, WP-12, WP-15–WP-17 | L | R7; D-20 |
| WP-19 | Windows specialist: capture/window/clipboard/shell adapters and packaging | `crates/fs-platform/src/windows/`; `packaging/windows/` | Phase 6 gate and frozen platform contracts | L | R5, R6, R7 |
| WP-20 | Wayland specialist: portals, per-output overlay capability, clipboard lifetime | `crates/fs-platform/src/linux/wayland/` | Phase 7 gate; platform contracts | L | R5, R6, R8 |
| WP-21 | X11 specialist: direct/portal capture policy, monitor mapping, overlays, selection ownership | `crates/fs-platform/src/linux/x11/` | Phase 7 gate; platform contracts | L | R5, R6, R8; D-21 |
| WP-22 | Linux service specialist: D-Bus, daemon, common tray/autostart/instance adapters, packaging | `crates/fs-platform/src/linux/{dbus,services}/`; `crates/fs-app/src/linux_daemon/`; `packaging/linux/` | Phase 7 gate; WP-18 contracts; WP-20/WP-21 for completion | L | R8; F6 |
| WP-23 | Settings worker: four tabs, resolver, shortcut conflicts, live reload | `crates/fs-ui/src/settings/` | Phase 8 gate; WP-02, WP-13 | L | R2, R9; D-13 |
| WP-24 | Auxiliary worker: launcher, history/migration, upload and update services, auxiliary windows | `crates/fs-app/src/auxiliary/`; `crates/fs-ui/src/auxiliary/` | Phase 8 gate; export/shell contracts | L, staged | R9; D-03/D-05/D-14–D-19 |
| WP-25 | Localisation worker: message catalogue, conversion, plural/fallback checks | `crates/fs-ui/src/i18n/`; `locales/`; `xtask/src/i18n/` | Phase 8 gate; message-ID contract from WP-00 | M | R9; `data/translations/` |

WP-00 introduces a minimal English message-ID facade early so phase 9 does not require
editing every worker's files. Similarly, the tool registry includes action descriptors
early, with capability availability explicit; action tools do not implement network,
filesystem or native-window side effects themselves. WP-24 may be split into successive
launcher/history and upload/update briefs, maintaining one ownership lease at a time.

### 3.1 Source-reference index

These are repository paths at historical source revision
`e71d5ed161fd9d1546688f9cfacc8811e1429841`, not basename-only citations or a current
file inventory. Workers narrow them to symbols and line ranges in their fixtures and
record that source base revision. Test sources and assets are data to read and
transcribe, never commands to run.

| Group | Read-only source paths and purpose |
|---|---|
| R1 — geometry and requests | `src/utils/dprscaling.cpp`, `src/utils/monitorfocus.cpp`, `src/utils/resizehandles.cpp` and their headers; `src/core/capturerequest.cpp`; `tests/tst_dprscaling.cpp`, `tests/tst_monitorfocus.cpp`, `tests/tst_resizehandles.cpp` |
| R2 — configuration | `src/utils/confighandler.cpp`, `src/utils/confighandler.h`, `src/utils/valuehandler.cpp`, `src/utils/valuehandler.h`; `src/config/cacheutils.cpp`, `src/config/configresolver.cpp`; `flameshot.example.ini` |
| R3 — rendering and tools | `src/tools/capturetool.h`, `src/tools/capturecontext.cpp`, `src/tools/toolfactory.cpp`, `src/tools/abstracttwopointtool.cpp`, `src/tools/abstractpathtool.cpp`, `src/tools/abstractactiontool.cpp`; `src/tools/pencil/penciltool.cpp`, `src/tools/line/linetool.cpp`, `src/tools/arrow/arrowtool.cpp`, `src/tools/selection/selectiontool.cpp`, `src/tools/rectangle/rectangletool.cpp`, `src/tools/circle/circletool.cpp`, `src/tools/marker/markertool.cpp`, `src/tools/pixelate/pixelatetool.cpp`, `src/tools/invert/inverttool.cpp`, `src/tools/text/texttool.cpp`, `src/tools/text/textwidget.cpp`, `src/tools/text/textconfig.cpp`, `src/tools/circlecount/circlecounttool.cpp`; `src/utils/colorutils.cpp`, `src/utils/globalvalues.cpp` |
| R4 — editor | `src/widgets/capture/capturewidget.cpp`, `src/widgets/capture/capturetoolobjects.cpp`, `src/widgets/capture/modificationcommand.cpp`, `src/widgets/capture/selectionwidget.cpp`, `src/widgets/capture/buttonhandler.cpp`, `src/widgets/capture/multimonitorcapturesession.cpp`, `src/widgets/capture/capturebutton.cpp`, `src/widgets/capture/capturetoolbutton.cpp`, `src/widgets/capture/colorpicker.cpp`, `src/widgets/capture/magnifierwidget.cpp`, `src/widgets/capture/notifierbox.cpp`, `src/widgets/capture/overlaymessage.cpp`; `src/widgets/panel/sidepanelwidget.cpp`, `src/widgets/panel/utilitypanel.cpp`, `src/widgets/panel/colorgrabwidget.cpp`, `src/widgets/colorpickerwidget.cpp` |
| R5 — capture and windows | `src/utils/screengrabber.cpp`, `src/utils/desktopinfo.cpp`, `src/utils/monitorpreview.cpp`; `src/core/flameshot.cpp:35-55` (macOS level), `src/core/flameshot.cpp:189-233` (overlay policy); `src/widgets/capture/multimonitorcapturesession.cpp` |
| R6 — export | `src/utils/filenamehandler.cpp`, `src/utils/strfparse.cpp`, `src/utils/screenshotsaver.cpp`, `src/core/capturerequest.cpp`; `src/tools/save/savetool.cpp`, `src/tools/copy/copytool.cpp`, `src/tools/pin/pintool.cpp`, `src/tools/pin/pinwidget.cpp`; `tests/path_option.sh:16-50`, `tests/action_options.sh` |
| R7 — CLI and shell | `src/cli/commandlineparser.cpp`, `src/cli/commandargument.cpp`, `src/cli/commandoption.cpp`, `src/main.cpp`, `src/windows-cli.cpp`; `src/core/flameshot.cpp`, `src/core/flameshotdaemon.cpp`, `src/core/globalshortcutfilter.cpp`, `src/core/signaldaemon.cpp`; `src/widgets/trayicon.cpp`, `src/utils/abstractlogger.cpp`; `src/tools/move/movetool.cpp`, `src/tools/undo/undotool.cpp`, `src/tools/redo/redotool.cpp`, `src/tools/exit/exittool.cpp`, `src/tools/accept/accepttool.cpp`, `src/tools/sizeincrease/sizeincreasetool.cpp`, `src/tools/sizedecrease/sizedecreasetool.cpp`; `data/shell-completion/` |
| R8 — Linux service | `src/core/flameshotdbusadapter.cpp`, `src/core/flameshotdbusadapter.h`, `src/core/flameshotdaemon.cpp`, `src/core/flameshot.cpp`, `src/utils/screengrabber.cpp`, `src/utils/desktopinfo.cpp`, `src/utils/screenshotsaver.cpp`, `src/utils/systemnotification.cpp` |
| R9 — settings and auxiliary | `src/config/configwindow.cpp`, `src/config/generalconf.cpp`, `src/config/visualseditor.cpp`, `src/config/shortcutswidget.cpp`, `src/config/filenameeditor.cpp`, `src/config/uicoloreditor.cpp`, `src/config/colorpickereditor.cpp`; `src/widgets/capturelauncher.cpp`, `src/widgets/infowindow.cpp`, `src/widgets/uploadhistory.cpp`, `src/widgets/imagelabel.cpp`; `src/tools/launcher/applaunchertool.cpp`, `src/tools/launcher/applauncherwidget.cpp`, `src/tools/launcher/openwithprogram.cpp`; `src/utils/desktopfileparse.cpp`, `src/utils/winlnkfileparse.cpp`, `src/utils/history.cpp`; `src/tools/imgupload/imguploadertool.cpp`, `src/tools/imgupload/storages/imgur/imguruploader.cpp`; `src/core/flameshotdaemon.cpp`; corresponding `.ui` files and `data/translations/` |

## 4. Dependency DAG, waves and critical path

The catalogue is the detailed dependency graph. This condensed DAG shows the major
joins; braces mean independent branches, not multiple owners of shared files.

```text
WP-00 contracts + baseline
  ├─ WP-01 geometry ─┬─ WP-02 config
  │                 ├─ WP-04 painter ─┬─ WP-05 text
  │                 │                ├─ WP-06 effects/assets
  │                 │                └─ WP-07 tool/document base
  │                 │                     ├─ WP-08 drawing
  │                 │                     ├─ WP-09 effects tools (+ WP-06)
  │                 │                     └─ WP-10 text/actions (+ WP-05)
  │                 └─ WP-17 CLI (also needs WP-02)
  └─ WP-03 macOS spike ── GO ── WP-11 native capture/window
                            └─ permits full WP-04/tool investment

{WP-04, WP-07..11} ── WP-12 editor
{WP-01,02,05,06}   ── WP-13 chrome ──┐
{WP-05,10}        ── WP-14 text UI ──┴─ phase 4 integration gate
{WP-01,02,04}     ── WP-15 export ── WP-16 clipboard/pin (+ WP-11)
{editor, exports, WP-17} ── WP-18 shell ── phase 6 gate
  ── WP-19 Windows ── phase 7 gate
  ── {WP-20 Wayland, WP-21 X11, WP-22 daemon} ── phase 8 gate
  ── {WP-23 settings, WP-24 auxiliary, WP-25 i18n} ── phase 9 gate
```

| Wave | Suggested worker allocation, at most four workers | Integration checkpoint |
|---|---|---|
| A — foundations and feasibility | Geometry WP-01; config WP-02 against frozen geometry; macOS probe WP-03. Use a fourth only for a narrowly scoped text probe after its contract exists. | F1/F4 foundations and native spike decision. No broad renderer fan-out on an unresolved window strategy. |
| B — renderer foundations | Painter WP-04; text WP-05 using the image/trace contract; production macOS WP-11. When the painter lands, assign WP-06 and WP-07 to free workers. | F3 primitives, pixel/text contracts, compilable native adapter. |
| C — tool groups | WP-08 drawing; WP-09 effects; WP-10 text/actions; fourth worker finishes WP-11 or WP-13 chrome. | Registry coverage, tool traces and effects properties; phase 2 then phase 3 gates. |
| D — editor vertical slice | WP-12 single editor owner; WP-13 chrome; WP-14 inline text; optional WP-15 filename/export foundations. | Real Rust macOS capture → select → draw → undo → accept/cancel, with config reload. |
| E — usable macOS application | WP-15 export; WP-16 clipboard/pin; WP-17 CLI. WP-18 begins lifecycle work against accepted contracts when a slot frees. | Phase 5 exports, then phase 6 shell/CLI; editor owner handles integration events. |
| F — Windows | WP-19 native specialist; other workers perform disjoint Rust conformance/feature review or finish accepted cross-platform corrections through ownership handoffs. | Phase 7 native-host evidence. Do not invent extra implementation work to fill slots. |
| G — Linux | WP-20 Wayland; WP-21 X11; WP-22 daemon. Optional fourth handles a separately leased test/review package. | Both Linux display paths and clipboard lifetime, then F6. |
| H — complete product | WP-23 settings; WP-24 auxiliary; WP-25 translations. Editor and shell owners integrate through their existing boundaries. | Phase 9 functionality, translation coverage and full release evidence. |

The macOS critical path is **contracts → geometry/config plus native go/no-go →
painter/tool base → complete tools and native capture → editor/text-focus integration
→ exports → CLI/shell**. Text layout or native focus failures can become the critical
path; review them in wave A/B, not at the end of phase 4. Windows, Linux and auxiliary
work extend the product critical path after the macOS milestone. Early CLI parsing or
filename work may fill an idle slot, but cannot displace a blocked macOS critical-path
package. A phase number is a release gate, not a requirement to idle independent work.

## 5. Nine implementation phases and exit gates

Each gate includes reviewed evidence for applicable SPEC F1–F6 contracts, correction
IDs, clean Rust formatting/lints, appropriate target tests, and user-facing difference
rows. A mock-only pass cannot close a native platform gate. Untested hardware or
compositor coverage is recorded as a release limitation, not marked green.

### Phase 1 — Config file compatibility and pure geometry

**Packages:** WP-00–WP-02; WP-03 runs alongside them.

Port half-open geometry with explicit Qt inclusive-edge adapters, edge-based DPR
rounding, monitor focus/latching, resize handles and request data. Transcribe the three
QtTest sources into Rust cases. Implement the QSettings subset, persisted button IDs,
colour/list/shortcut encodings, legacy migration, global error state, validation order,
atomic persistence and reload notifications. Resolve the F1 byte-round-trip distinction.
Ship D-01, D-02, D-07 and D-13 in their underlying config APIs from the outset.

**Gate G1:** F1 corpus and F4 geometry pass headlessly; malformed input and migration
cases have reviewed expectations; unknown format assumptions are explicit. The native
spike has a go/no-go report before the large renderer allocation starts.

### Phase 2 — Rendering core and tool models

**Packages:** WP-04–WP-10, with WP-00 registry integration.

Build the traceable painter and test its state restoration, square-cap defaults,
width-zero cosmetic strokes, clipping, opacity/blend handling and image conversions.
Complete text shaping/measurement, icons and effects. Port drawing, image-effect,
text/counter and action groups independently against the frozen API. Register every
implemented tool from SPEC §5.5, respecting platform/feature availability; CANCEL
remains a reserved ID, not a fabricated twenty-fifth implementation.

Use immutable document snapshots and a bounded undo model. Specify D-08's seeded
algorithm, dependency versions, sampling order, float/rounding policy and vectors;
selecting `rand_chacha` and `rand_distr` alone does not establish cross-platform output
stability. Test the intended fringe-only dependence without analysing recovery attacks.

**Gate G2:** F3 draw-call and geometry assertions pass; action tools produce the right
events rather than meaningless image snapshots. Premultiplied-alpha, blur structure,
pixelate and controlled-font cases pass. Selected Rust PNGs have explicit review
records. Text-probe risks have a documented implementation path.

### Phase 3 — macOS capture and overlay window

**Packages:** WP-11; promote only approved findings from WP-03.

Implement ScreenCaptureKit capture, permission preflight/request outcomes, monitor
enumeration, full-desktop composition and native overlay lifetime. Validate actual API
availability and packaging prerequisites. Correct mixed-DPI offsets under D-22 using
explicit canvas-coordinate mapping. Test negative origins, stacked displays, gaps,
rotation and display changes; do not infer placement from the first screen's ratio.

Use the agreed single-window macOS policy, window-level control and native-fullscreen
setting. Integrate native events into the Rust event loop without nested blocking loops.

**Gate G3:** a Rust-only probe/application captures and displays on the tested macOS
hosts, reports permission denial/cancellation cleanly, preserves focus and first-click
behaviour, and releases resources on close. Spaces/fullscreen and mixed-DPI results
are recorded. The support matrix names tested OS/architecture combinations only.

### Phase 4 — Interactive editor

**Packages:** WP-12–WP-14; WP-00 wires the macOS bootstrap.

Deliver one vertical slice first: capture → selection → pencil → undo → accept/cancel.
Then complete the ordered ten-step press handling, move dead-zone, all handles/modifiers,
Escape cascade, shortcuts, hit masks, layer selection/renumbering and tool lifecycle.
The editor owner alone changes input arbitration and document transitions. Chrome and
text workers consume immutable views and return commands.

Finish button rings/edge fallback, side panel, colour picker, geometry indicator,
magnifier, help and size notifier in this phase, not in phase 9. Integrate text editing,
IME preedit/commit, selection, word/line deletion, Escape precedence and metric-aware
preview. Keep selection decorations out of exported content (A-01), invalidate caches
through downstream image-dependent objects (A-02), and union old/new dirty regions
for one undo/redo recomposition (D-23).

**Gate G4 — first editor/config milestone:** F4 event-replay tests and F3 rendering
pass; a Rust macOS session exercises every available tool and config reload. Synthetic
tests cover unavailable multi-monitor arrangements. Native IME/focus tests and reviewed
screenshots have no unresolved blocking drift. Export can still use a test sink here.

### Phase 5 — macOS export paths

**Packages:** WP-15–WP-16, with editor-owner completion-event integration.

Implement PRINT_GEOMETRY → PRINT_RAW → SAVE → COPY → PIN → UPLOAD ordering, recording
feature-disabled upload explicitly until phase 9. Support crop coordinates, native save
dialog/fixed path, encoder selection, JPEG quality, raw stdout, save-after-copy,
copy-path-after-save and pin-window lifecycle/zoom. Clipboard uses supported native
image types with independently decoded bytes in tests. Keep diagnostic text off raw
image stdout. Derive filename cases from source with D-04/D-06 corrected rules.

**Gate G5:** F5 includes all nine path-script scenarios plus escape/collision and
suffix-precedence cases. Rust task-spy tests assert ordering, cancellation and failure
behaviour. Encoded pixels and geometry match the selected document region; pasteboard
content survives editor close as required; native save/pin paths are verified on macOS.

### Phase 6 — CLI parity, tray, hotkeys and application lifecycle

**Packages:** WP-17–WP-18.

Implement the exact parser/help surface from the source rather than adapting clap's
defaults. Apply D-09 nonzero parse failure, D-10 `showHelp`, D-11 flag handling and
D-12 advertised region forms. Connect capture delays and implicit save tasks, shell
state transitions, instance routing, tray/hotkeys, signal exits, macOS bundle/focus and
logging (D-20). Keep headless help/config checks independent of display initialisation.
The `launcher` and settings-GUI entrypoints remain explicitly deferred until phase 9;
parsing their commands is not evidence those windows are implemented.

**Gate G6 — macOS primary release:** F1–F5 pass for delivered functionality. CLI
stdout/stderr/status snapshots and Rust process tests pass, including error/cancel
paths. Tray and hotkey capture use the same editor path. Record deferred auxiliary
features clearly. Measure SPEC §7 budgets on the Rust build with host/display details;
performance failures are addressed or explicitly resolved before declaring acceptance.

### Phase 7 — Windows

**Package:** WP-19; existing owners integrate platform-neutral changes by request.

Implement the proposed Windows capture backend and native window, clipboard, tray,
hotkey, autostart and instance adapters. Verify physical-pixel stitching and DPI
awareness against `src/utils/screengrabber.cpp`, including non-horizontal layouts;
do not assume a macOS coordinate policy transfers unchanged. Support portable and
non-portable config paths and the Windows CLI/console behaviour.

**Gate G7:** F1–F5 applicable suites pass on Windows and macOS. Windows-native capture,
mixed-DPI input/crop, text/IME, export, pins, hotkeys and process lifetime have evidence.
The native adapter introduces no platform dependencies into pure crates.

### Phase 8 — Linux Wayland, X11, daemon and D-Bus

**Packages:** WP-20–WP-22 in parallel.

For Wayland, implement portal Screenshot permission/response/cancellation and image
mapping first. Evaluate `ashpd`, `wl-clipboard-rs` and optional `libwayshot` through
actual capability detection; wlroots capture is not a universal fallback. For X11,
reconcile portal-first versus direct capture policy with `useX11LegacyScreenshot` and
port `x11rb` capture/overlay behaviour, fixing D-21 per-screen scaling. Test clipboard
ownership after the editor process exits on both paths.

Implement daemon lifetime, pins, idle exit, instance forwarding and the SPEC F6 D-Bus
names/signatures, including calls with an empty interface. Assess legacy payloads only
against source rules and available captured fixtures. A versioned replacement format
requires an explicit interoperability note; unchanged method signatures alone do not
make old payloads compatible.

**Gate G8:** native Rust tests cover at least the agreed Wayland environments and an
X11 session, portal denial/cancel/timeouts, fractional scaling, focus and clipboard
owner lifetime. F6 uses Rust clients and fake service fixtures, never an upstream
daemon. Record precisely which legacy payloads are accepted. All earlier platform
contracts remain green.

### Phase 9 — Settings, auxiliary features and i18n

**Packages:** WP-23–WP-25 in parallel, with shell/editor owners retaining their files.

Deliver four settings tabs, resolver/error views and live config/shortcut updates.
Implement launcher/open-with, history thumbnails and sidecar metadata migration,
feature-gated Imgur upload/delete, update checking and information/history windows.
Apply D-03, D-05 and D-14–D-19. Tests use Rust HTTP mocks and fixture responses rather
than real uploads. Preserve feature-disabled builds and platform-specific availability.

Convert the translation catalogue with an approved Fluent/gettext decision, preserving
message context, substitutions, plural intent and fallback rules. Check the actual
catalogue inventory instead of assuming every file is a complete locale. Integrate
long strings, RTL and mixed-script text into settings and editor snapshot review.

**Gate G9 — complete scope:** all SPEC contracts and feature configurations pass on
their supported hosts, all observable divergence rows are present, migration/error
paths are tested, and translation review is complete. Recheck Rust performance budgets
where this phase changes startup, idle memory or binary size.

## 6. Verification and evidence protocol

### 6.1 Source-derived conformance, not differential testing

Maintain a fixture manifest with: fixture ID, inputs, expected result or property,
source path and line range, source base revision, SPEC section/D-ID, derivation and
review status. A citation checker validates paths/ranges and fixture coverage; a human
review establishes whether the cited code supports the expectation. Existence of the
cited line alone is insufficient. Keep defect-derived expectations distinct from
unchanged-source transcriptions and mathematical properties.

| Contract | Rust verification and required evidence |
|---|---|
| F1 | QSettings escape/list/variant vectors, effective config values, malformed/missing values, shortcuts and migration; explicit byte-preservation versus canonical-write cases. Use `flameshot.example.ini:4` as a known serialized vector. Any installed user config is optional input read with permission, never a file to overwrite. |
| F2 | Hand-derived argv/help/error/output/status fixtures from `src/cli/commandlineparser.cpp` and `src/main.cpp`; Rust process tests run only the newly built Rust binary. Fixed outcomes cite D-09–D-12. |
| F3 | Trace primitive/state ordering independently from pixels; numeric geometry; alpha/compositing and image-effect properties; reviewed Rust snapshots for visual regressions. Draw-call traces alone cannot verify image-dependent composition, fonts or cache invalidation. |
| F4 | Transcribe inputs/assertions from `tests/tst_dprscaling.cpp`, `tests/tst_monitorfocus.cpp`, `tests/tst_resizehandles.cpp`. Add edge adjacency, no-enlargement, bounds, flip/one-pixel rules and editor event-replay properties. Do not execute QtTest. |
| F5 | Transcribe all nine `tests/path_option.sh` scenarios into isolated Rust temporary directories with controlled time/locale. Derive exact results from `src/utils/filenamehandler.cpp`, `src/utils/strfparse.cpp` and saver/CLI validation; include D-04/D-06 expectations. Never run the script. |
| F6 | Rust D-Bus clients, serialization fixtures and daemon-lifetime tests; explicit supported-payload matrix. No running C++ peer or claimed differential interoperability evidence. |

Read `tests/action_options.sh` only for scenario intent; rewrite useful task-order and
side-effect cases against Rust fakes. Never invoke it through a generic test target.

### 6.2 Pixel, geometry and snapshot checks

- Cover small/large, inverted and degenerate geometry; size 1/default/50; light/dark
  colours; tool-specific styles and modifiers. Use representative reviewed PNGs and
  broad property/trace coverage rather than unreviewable duplicate snapshot products.
- Exercise genuinely transparent/partially transparent image inputs as well as opaque
  screenshots. Inversion preserves alpha and valid premultiplied bounds; use explicit
  rounding tolerances at low alpha. Opaque pixels remain opaque after translucent
  Marker compositing, before and after Invert. Verify both operation orders.
- A scalar/reference implementation written in Rust can check a raster or cache
  optimisation against the same documented rule. An uncached sequential compositor
  must agree with the cached one when preceding tools change, move, delete or undo.
- Preserve the two blur render operations using the original source crop at radii 10
  and 12; do not silently feed pass one's output into pass two as a serial convolution.
  Test impulse symmetry, edge handling, constant-colour behaviour and alpha bounds
  against the chosen Rust rule. The application source cannot supply a pixel-exact
  Qt-kernel baseline.
- Use licensed, fixed font fixtures for deterministic shaping/layout cases. Separately
  test resolved platform fonts by documented rules and tolerances. Cover combining
  marks, multiline text, RTL, fallback glyphs, IME preedit/commit and caret positioning.
- Snapshots originate only from Rust. Record the reviewed source/rule and reviewer per
  baseline; regenerated output is pending until reviewed. Do not automatically accept
  an entire snapshot directory. No pixel-exact antialiasing contract is implied.

### 6.3 Checks at integration

Run package tests while developing, then the affected workspace suites and target/feature
checks after integration. Required Rust checks include `cargo fmt --check`, appropriate
`cargo test` invocations, and `cargo clippy --all-targets --all-features -- -D warnings`
where the feature set is valid. The integrator defines separate jobs for mutually
exclusive native features, each supported OS, default features and optional upload
features; do not interpret one macOS all-features run as Linux or Windows validation.

CI uses Rust workspace commands explicitly and never existing CMake or shell-test
entrypoints. Native capture/window/IME/clipboard evidence comes from the Rust app or
Rust probe on real target hosts, supplemented by fake-adapter tests for errors and
synthetic monitor layouts. Record measured timings/memory with build mode, machine,
display layout and permissions; never compare performance to an installed original.

## 7. Risk register and spike go/no-go decisions

Time-box a spike to one small proof and one remediation pass, then require an
architect decision. An unresolved blocker pauses its dependants; it does not turn
into a second production architecture maintained by an isolated worker.

| Risk / owner | Rust-only probe and go criteria | No-go / response |
|---|---|---|
| macOS window levels, Spaces, native fullscreen / WP-03 | Packaged minimal overlay; verify level 26 behaviour above the menu bar, normal/fullscreen Spaces, activation/Dock policy, close/reopen and capture permission paths on recorded hosts. | If the selected eframe viewport cannot preserve native control/lifetime, prove the narrow raw-winit/egui bridge proposed in DESIGN Q4. Retain the chosen stack; a larger stack change requires a user decision. Block large renderer investment until there is a viable shell path. |
| Viewports, focus and mixed DPI / WP-03, WP-11 | Verify first click, key focus, pointer mapping, negative origins and pixel/logical conversions; extra viewport creation/destruction is a capability probe, not an unapproved macOS UX change. | Reject coordinate models that lose per-monitor mapping. Resolve window ownership and screen-layout policy before editor fan-out. Synthetic layout tests complement, not replace, native evidence. |
| Text editing, IME, preview/export metrics / WP-05, WP-14 | Use the same resolved font inputs and explicit layout policy; compare glyph advances/line breaks/bounds and caret/selection/IME candidate placement across scale factors. Commit/cancel must preserve text and shortcut precedence. | Shared outer measurements are not enough. Test an egui layout adapter or revised editing/render bridge. If drift or IME correctness is unresolved, block G4 and request a design decision rather than accepting misaligned text. |
| Premultiplied inversion / WP-06, WP-09 | Straight-alpha conversion → RGB inversion → repremultiplication preserves alpha; controlled translucent vectors pass. Marker over opaque background remains opaque. | Fix conversions/rounding at the renderer boundary; do not weaken the test to match incorrect alpha. Trace accumulated-image inputs as well as draws. |
| Blur / WP-06 | Specify kernel/radius mapping, edge mode and alpha rule; preserve the two source-crop render operations and review Rust output/properties. | If the intended visual rule cannot be agreed, keep the insecure-blur branch blocked. Do not label an invented kernel a verified Qt match. |
| Config codec / WP-02 | Known variant blob, escaping and edits/migration semantics have independently reviewed vectors. | Resolve unsupported encodings explicitly; never silently reset a user's config to defaults because a convenience INI crate cannot represent it. |
| Compositing/cache performance / WP-12 | Cached and simple sequential Rust compositors agree through edit/undo sequences; measure 4K workloads against SPEC budgets. | Repair invalidation before optimising further; keep correctness evidence independent of performance evidence. |
| Linux portals and clipboard / WP-20–WP-22 | Portal consent/cancel/timeout, response-image geometry and per-output window capabilities work on the agreed compositor matrix; image/text remain available after editor exit with a live owner where required. | Detect capabilities and report unsupported operations. Do not assume global pointer access, arbitrary window placement, wlroots protocols or clipboard persistence on every compositor. Keep daemon ownership requirements explicit. |
| Dependency/native availability / WP-00 and platform owners | Resolve/build the actual target-gated dependency/feature graph, record minimum API availability and absence of Qt/C++ implementation dependencies. | Replace or narrow an adapter through an API request; do not copy DESIGN version numbers into a release guarantee. System native APIs remain permissible. |

## 8. Kickoff checklist

- [ ] Confirm that this run is planning only or explicitly authorised implementation;
      preserve all existing uncommitted files and assign one integration worktree.
- [ ] Name the architect/integrator and three workers; reserve a fourth for an
      independent package after its contracts are ready.
- [ ] Review §1.1 discrepancies, resolve the contracts needed by wave A, and assign
      remaining decisions owners and blocking gates.
- [ ] Inventory the current source revision, docs, assets and conformance inputs;
      record that C++/QtTest/shell-script execution and installed Flameshot are excluded.
- [ ] Create the Rust workspace skeleton, native feature boundaries, test entrypoints,
      licence metadata and citation/review schema through WP-00.
- [ ] Freeze geometry, image, config, tool/action and platform contracts; publish a
      baseline bundle including required uncommitted and untracked files.
- [ ] Allocate disjoint WP-01, WP-02 and WP-03 worktrees/briefs. Verify their baseline
      hashes and ownership leases before starting work.
- [ ] Agree on macOS probe hosts, screen layouts, IME input methods and a time-boxed
      go/no-go review. Record deployment targets only after validation.
- [ ] Set up Rust-only package checks and fixture review. Keep future native-host
      gates visible rather than substituting headless mock results.
- [ ] Schedule the first integration review at G1/native feasibility; continue with
      reviewed patch bundles and no commits or pushes unless explicitly authorised.
