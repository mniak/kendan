# Rust port: differences from upstream

The Rust port is under development. Entries below describe implemented foundations,
not a release claiming complete Flameshot compatibility. The `preview` command opens
a synthetic editor; it does not capture the screen. Existing Flameshot configuration
is never rewritten by the development `config --check <path>` command.

| ID | Area | What changed for the user | Upstream reference |
|---|---|---|---|
| D-09 | Development CLI | Invalid invocations return exit status 1 instead of success. The current development command set is smaller than upstream's. | `src/main.cpp:471-473,698-700` |
| D-24 | Configuration foundation | An invalid setting produces a diagnostic and a local fallback while unrelated valid settings remain active. Reading/checking configuration does not modify it. | `src/utils/confighandler.cpp:526-554` |
| D-25 | Geometry foundation | Fitting a crop with a different aspect ratio no longer enlarges either dimension while reducing the other. | `src/utils/dprscaling.cpp:19-22` |

Other fixes
remain planned until their implementation and verification are recorded here.
