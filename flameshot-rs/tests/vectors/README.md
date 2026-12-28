# Evidence for the initial implementation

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

Source files establish upstream behaviour. Corrected behaviour cites the specification
decision instead. Rust snapshots and passing unit tests alone do not establish native
capture or visual equivalence. The original QtTest and shell scripts are never run.
