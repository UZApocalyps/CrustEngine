# Phase 3 — Scanner

**Status:** ✅ Implemented (awaiting approval): engine (`crust-core`) and interface (`crust-gui`). The CLI REPL is deferred (low priority). Screenshots below and in [`docs/screens/`](../screens/).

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
- [x] `views/scanner.rs`: form (value, or two values for "between"; type; comparison adapted to the context — first scan or next scan; collapsible options: alignment, float tolerance, region filters, address range).
- [x] "First scan", "Next scan", "New scan", "Cancel" buttons; the scan runs in a background thread with `ScanControl`; animated progress bar bound to a live value (`live_w_frac`), so the view is not rebuilt while scanning.
- [x] Clickable breadcrumb of the history (*Exacte 100 → A diminué → …*), plus an undo button.
- [x] `widgets/results_table.rs`: virtualized table; results read on demand with `ScanResults::page` (cached 128-row pages); `module+offset` address when possible; current value refreshed ~10×/s for the bound (visible) rows only, with a soft flash when it changes; previous value; total count and "snapshot" state for the unknown value.
- [x] `views/saved_addresses.rs`: resizable bottom panel, animated "freeze" switch (`FreezeManager`), renamable description (`F2` or double-click), live value editable by double-click, adjustable freeze interval.
- [x] Double-click, `Enter` or the "Garder" button adds a result to the saved addresses. *(Drag-and-drop not done.)*
- [x] Save/load with the native file dialogs (`Tx::save_file` / `Tx::open_file`, feature `native-file-dialog`); load warnings shown in a `Toast`.
- [x] Shortcuts: `Enter`, `Ctrl+N`, `Ctrl+Z`, `Space`, `Del`, `F2`, `Esc` (cancel a scan or an edit); `Ctrl+1…4` for the tools (Scanner first).
- [x] Demo scenes and screenshots in `docs/screens/`.
- [x] Headless runtime tests: first scan → next scan → keep → edit → freeze → unfreeze/remove; cancel; undo / breadcrumb / new scan; invalid input; save/load through the (resolved) file dialogs.
- [x] Real run against `test-target`, fully scripted: `bash scripts/essai-reel-gui.sh` (see below).

### Engine fix found by the interface
- [x] A next scan grouped nearby addresses into one read window; when that window crossed two regions the read stopped early and valid addresses were dropped. They are now re-read one by one (test `next_scan_window_across_two_regions`).

## Screenshots

| | |
|---|---|
| Empty scanner — [`scanner.png`](../screens/scanner.png) | Options open, "between" mode — [`scanner-options.png`](../screens/scanner-options.png) |
| Scan in progress — [`scanner-progres.png`](../screens/scanner-progres.png) | Results — [`scanner-resultats.png`](../screens/scanner-resultats.png) |
| History of several scans — [`scanner-historique.png`](../screens/scanner-historique.png) | Saved addresses with freezing — [`adresses-gardees.png`](../screens/adresses-gardees.png) |
| Light theme — [`scanner-resultats-clair.png`](../screens/scanner-resultats-clair.png) | Light theme — [`adresses-gardees-clair.png`](../screens/adresses-gardees-clair.png) |
| Real run on `test-target` — [`essai-reel.png`](../screens/essai-reel.png) | |

![Saved addresses](../screens/adresses-gardees.png)

## How to run

```sh
cargo run -p crust-gui                       # real processes
cargo run -p crust-gui -- --demo             # fake processes (the demo memory can be scanned)
cargo run -p crust-gui -- --scene scanner-historique --snap out.png
```

Real run (Windows, Git Bash): `cargo build -p crust-gui -p test-target && bash scripts/essai-reel-gui.sh`.
The script starts `test-target` with its standard input fed by `sleep`/`echo` (`1`, `1`, `p`, `q`) and
replays a Rune script in real time (`--script … --realtime --snap`) without a window: attach, exact
`i32` scan of 100, (test-target loses 7 HP), next scan "A diminué", double-click the row whose address
was printed by `p`, set it back to 100, freeze it, rename it, (test-target loses 7 HP again), and `p`
must print 100. It prints `RÉUSSI` and leaves the final capture in `target/essai-reel/final.png`.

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
