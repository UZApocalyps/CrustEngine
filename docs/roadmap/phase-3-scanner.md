# Phase 3 — Scanner

**Status:** 🚧 Engine done (`crust-core`); CLI REPL deferred (low priority); interface to do.

## Goal

The core of the tool: find a value through several successive scans, keep addresses, change them and freeze them. Logic in `crust-core`, interface in `crust-gui`, equivalent commands in the CLI.

## Tasks

### Values and comparisons (`value.rs`)
- [x] Extend `ValueType`: UTF-8 string, UTF-16 string, byte sequence, "all integers" option.
- [x] Input parsing for these new types (with tests).
- [x] Float comparison with tolerance (rounded to the number of decimals typed).
- [x] Comparison types: exact, between two values (inclusive), greater / smaller than, unknown, increased, decreased, increased by N, decreased by N, changed, unchanged.

### Scan engine (`scan.rs`)
- [x] Structures: `ScanOptions` (type, alignment, regions, address range), `ScanResults`, `ScanSession`.
- [x] First scan: reading in 64 KiB blocks with overlap, for values that straddle two blocks.
- [x] Parallelism per region with `rayon`.
- [x] Skip an unreadable or vanished region without crashing.
- [x] Alignment defaults to the size of the type, with a "not aligned" option.
- [x] "Unknown value" first scan: **snapshot** of the regions, not addresses one by one.
- [x] Next scans: re-read the addresses and filter; the address list is created from the snapshot.
- [x] Scan history and `undo`.
- [x] Progress and cancellation (atomic counter + cancel flag).
- [x] Above a threshold (≈ 50 million results), store in a temporary file.
- [x] Tests with `MockMemory`: every scan type, a value straddling two blocks, a region that vanishes, cancellation.

### Freezing and table (`freeze.rs`, `table.rs`)
- [x] `freeze.rs`: background thread that rewrites the frozen values (100 ms by default, adjustable), clean stop.
- [x] `table.rs`: saved address (description, `module+offset` address when possible, type, frozen or not).
- [x] JSON save/load with `serde` + `serde_json`.
- [x] JSON round-trip tests; `module+offset` resolution with simulated modules.

### CLI (interactive mode with `rustyline`)
- [ ] Commands `scan`, `next`, `results`, `add`, `set`, `freeze`, `unfreeze`, `list`, `save`, `load`, `undo`, `reset`. *(deferred, low priority)*
- [x] Real end-to-end run against `test-target`: `cargo run -p crust-core --example scan_demo -- <pid>` (exact 100 → decreased → freeze; f32 unknown → increased). The interactive REPL (`rustyline`) is *deferred (low priority)*.

### Interface (`crust-gui`)
- [ ] `views/scanner.rs`: form (value, type, scan type adapted to the context, collapsible options).
- [ ] "First scan", "Next scan", "New scan", "Cancel" buttons; animated progress bar.
- [ ] Clickable breadcrumb of the history (*Exact 100 → Decreased → …*).
- [ ] `widgets/results_table.rs`: virtualized table (`module+offset` address, current value, previous value, highlighting of changes).
- [ ] `views/saved_addresses.rs`: resizable bottom panel, animated "freeze" checkbox, renamable description (`F2`), value editable by double-click.
- [ ] Double-click or drag-and-drop of a result to the saved addresses list.
- [ ] Save/load with the native file dialogs.
- [ ] Shortcuts: `Enter`, `Ctrl+N`, `Ctrl+Z`, `Space`, `Del`, `F2`.
- [ ] Demo scenes and screenshots in `docs/screens/`.

## Acceptance criterion

With the mouse, on `test-target`, I find the health in 2 to 3 scans (exact value, then "decreased"), I freeze it at 100, I lose HP and the value goes back to 100. Same thing with the speed (`f32`), starting from an "unknown value" scan. The interface stays smooth during the whole scan.

## Concepts to learn

- **Block scanning**: we read memory in 64 KiB pieces rather than byte by byte, which is much faster.
- **Block overlap**: a value can start at the end of one block and finish in the next.
- **`rayon`**: a crate that spreads work over all the CPU cores.
- **Snapshot**: a copy of memory to compare against later.
- **Float tolerance**: `1.5` cannot be compared exactly, so we round.
- **Background thread and cancellation**: an atomic flag that the scan checks regularly.
- **Virtualized table** (Rune): only draws the visible rows.
- **Native file dialog**: open/save through the standard Windows window.

## Risks and points of attention

- Memory: an "unknown" scan can use several GiB; plan a safeguard and a clear message.
- Values straddling two blocks: the classic source of bugs, to be tested first.
- Floats (`NaN`, tolerance) need dedicated tests.
- Freezing writes continuously: it must always be possible to stop it cleanly (app closing, target process closed).
- No scan logic in `crust-gui`.
- A process that closes during a scan must produce a `Toast`, not a crash.
