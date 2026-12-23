# Phase 2 — UI foundations (Rune)

**Status:** ✅ Implemented (awaiting approval). Screenshots in [`docs/screens/`](../screens/).

## Goal

Create the `crust-gui` application with Rune: window, theme, general layout, process picker, Modules and Regions views, live reading/writing of an address. At the end, the phase 1 scenario can be done entirely with the mouse.

## Tasks

### Setup
- [x] Create `crates/crust-gui` and add it to the workspace.
- [x] Add the Rune dependencies (`rune`, `rune-kit`) with the **same git URL and the same `rev`** (pinned on the `dev` branch, e.g. `080b627`).
- [x] `main.rs`: open an empty window, handle the `--snap`, `--scene`, `--tree` options.
- [x] `app.rs`: global state (attached process, active view), messages, channel to the background tasks.
- [x] `theme.rs`: dark and light palette, accent color, typography (monospace + normal), spacing, animation durations.
- [x] Respect the system setting "reduce animations".

### General layout
- [x] `views/shell.rs`: sidebar, main area, resizable bottom panel (empty for now, drag its top edge), status bar.
- [x] Sidebar: "attached process" block (name, icon, PID, 32/64-bit, "Change" button), navigation (only the tools that exist appear).
- [x] Status bar: attach status, short messages.

### Process picker
- [x] `views/process_picker.rs`: dialog (`Dialog`) with a list (`Table`), search field (`TextInput`) with instant filtering.
- [x] Columns: icon, name, PID, architecture; sorting by column; refresh button. *(The icon is a generated letter avatar: real `.exe` icon extraction needs `unsafe` Windows calls in `crust-core`, left for later.)*
- [x] Open the process through `crust-core` in a background thread; show the waiting state.
- [x] Access denied error: `Toast` with the action "Relancer en administrateur".

### Modules and Regions views
- [x] `views/modules.rs`: sortable and filterable table (name, base, size, path).
- [x] `views/regions.rs`: sortable and filterable table; options (writable / executable / image / mapped / private) with `SegmentedControl` or checkboxes.
- [x] Region listing in a background task.

### Read / write an address
- [x] `views/memory_rw.rs`: address field, type `Select`, value shown live (≈ 10 times per second), field to change it and a "Write" button.
- [x] Brief highlight when the value changes.
- [x] `widgets/editable_value.rs`: reusable "editable value" component (will be used by phase 3).

### Finishing touches
- [x] Error notifications in French; empty states ("Aucun processus attaché — choisissez-en un").
- [x] Basic shortcuts: `Ctrl+O` (choose a process), `Esc` (close a dialog), visible focus everywhere.
- [x] Demo scenes with `DemoMemory` (a `ProcessMemory` implementation in `crust-gui/src/demo.rs`): picker, modules, regions, read/write, empty state, access denied. `--list-scenes` lists them; `--demo` runs the window on the fake processes.
- [x] PNG screenshots in `docs/screens/`.

### Tests
- [x] Tests of the state logic (`app.rs`) without a window.
- [x] List filtering/sorting unit-tested (pure functions).
- [x] Scenes render with `--snap` without crashing.

## Acceptance criterion

The phase 1 scenario works entirely with the mouse in the interface (choose `test-target`, read the health, set it to 999), and the author is happy with the screenshots.

## Concepts to learn

- **View** (Rune): a function that describes the screen from the state.
- **State and messages**: the state is only changed in response to messages (a click, the result of a task).
- **"Live" value**: a value that is refreshed regularly without rebuilding the view.
- **Scene**: a demo screen with fake data, which can be rendered to PNG.
- **`motion`**: Rune's animation springs.
- **Background thread + channel**: a long task sends its result to the interface through messages.
- **Process icon**: extracted from the `.exe` through the Windows API (if needed, in `platform/windows.rs`).

## Risks and points of attention

- Rune is a **pre-release**: we pin a revision and only change it on purpose.
- No scan or memory-access logic in the views: everything goes through `crust-core`.
- Never block the interface thread (process list, regions).
- Icon extraction: may need `unsafe`; it must stay in `crust-core::platform::windows`.
- The exact names of the `rune-kit` components must be checked in the pinned revision.

## How to run

```sh
cargo run -p crust-gui                 # real processes (run as administrator for protected ones)
cargo run -p crust-gui -- --demo       # fake processes, no Windows access needed
cargo run -p crust-gui -- --list-scenes
cargo run -p crust-gui -- --scene memoire --snap docs/screens/memoire.png
```

Manual test of the acceptance criterion: start `target/debug/test-target.exe`, press `p` to print the
addresses, then in CrustEngine: `Ctrl+O` → type `test-target` → `Enter` (or double-click) → **Lire / écrire**
→ paste the address of `vie`, type `i32` → **Lire** → type `999` → **Écrire**. Press `p` in test-target: it
prints 999. Press `1` in test-target: the value in CrustEngine changes and briefly glows.

Note: Rune at the pinned revision requires Rust **1.99.1**; the repository now has a `rust-toolchain.toml`.

## Rune concepts

- **View**: a plain Rust function `fn view(state: &App, cx: &mut Cx<App>) -> El` that *describes* the
  screen from the state, by building a tree of elements (`row()`, `col()`, `text()`…). It never changes
  anything itself; Rune calls it again whenever the state changes and animates the differences.
- **State**: one struct (`App` in `app.rs`) that holds everything the screen shows. It is only changed in
  handlers (`.on_press(|s: &mut App| …)`, key handlers) or in `poll`, which runs at the start of each
  frame and receives the results of background threads through a channel (`Msg`). A background thread
  calls the *waker* given to `setup` so Rune knows a new frame is needed.
- **`Cx`**: the "context" passed to the view. It gives information about the environment (system dark
  mode, reduced motion, window size…) and lets the view set per-frame options. Handlers receive a `Tx`
  instead, to request things like a later wake-up (`wake_after`), quitting, or focus changes.
- **Scenes**: named functions that put the state in an interesting situation (`("memoire", memory)` in
  `scenes.rs`). With `--scene NAME --snap out.png` Rune renders that state to a PNG with the real
  renderer but without opening a window, on a virtual clock. `--script file.json` replays clicks and
  keys; `--tree` dumps the element tree. This is how the screenshots are made and checked.
- **Live values**: `LiveText` and `Live<f32>` are shared, thread-safe values bound directly to an element
  (`text(..).live_text(&slot)`, `el().live_opacity(..)`). A background thread can `set` them ~10 times a
  second and only those pixels update: the view is not rebuilt. `Live::pulse` plus a smoothed binding gives
  the soft "value changed" glow. Springs and smoothing automatically become simple fades when the system
  asks to reduce animations.
- **rune-kit**: the component library on top of Rune (`Table`, `Dialog`, `TextInput`, `Select`,
  `Checkbox`, `Button`, `Toast`…). Components read their colours and sizes from a `Kit`; `theme.rs` builds
  one from `assets/brand/palette.md` so kit components and our own elements share the same look.
  `Table` is virtualized: only the visible rows are built, whatever the number of rows.
