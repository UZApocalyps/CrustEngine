# Phase 2 — UI foundations (Rune)

**Status:** ⏳ To do (starts after phase 1 is approved).

## Goal

Create the `crust-gui` application with Rune: window, theme, general layout, process picker, Modules and Regions views, live reading/writing of an address. At the end, the phase 1 scenario can be done entirely with the mouse.

## Tasks

### Setup
- [ ] Create `crates/crust-gui` and add it to the workspace.
- [ ] Add the Rune dependencies (`rune`, `rune-kit`) with the **same git URL and the same `rev`** (pinned on the `dev` branch, e.g. `080b627`).
- [ ] `main.rs`: open an empty window, handle the `--snap`, `--scene`, `--tree` options.
- [ ] `app.rs`: global state (attached process, active view), messages, channel to the background tasks.
- [ ] `theme.rs`: dark and light palette, accent color, typography (monospace + normal), spacing, animation durations.
- [ ] Respect the system setting "reduce animations".

### General layout
- [ ] `views/shell.rs`: sidebar, main area, resizable bottom panel (empty for now), status bar.
- [ ] Sidebar: "attached process" block (name, icon, PID, 32/64-bit, "Change" button), navigation (only the tools that exist appear).
- [ ] Status bar: attach status, short messages.

### Process picker
- [ ] `views/process_picker.rs`: dialog (`Dialog`) with a list (`Table`), search field (`TextInput`) with instant filtering.
- [ ] Columns: icon, name, PID, architecture; sorting by column; refresh button.
- [ ] Open the process through `crust-core` in a background thread; show the waiting state.
- [ ] Access denied error: `Toast` with the action "Relancer en administrateur".

### Modules and Regions views
- [ ] `views/modules.rs`: sortable and filterable table (name, base, size, path).
- [ ] `views/regions.rs`: sortable and filterable table; options (writable / executable / image / mapped / private) with `SegmentedControl` or checkboxes.
- [ ] Region listing in a background task.

### Read / write an address
- [ ] `views/memory_rw.rs`: address field, type `Select`, value shown live (≈ 10 times per second), field to change it and a "Write" button.
- [ ] Brief highlight when the value changes.
- [ ] `widgets/editable_value.rs`: reusable "editable value" component (will be used by phase 3).

### Finishing touches
- [ ] Error notifications in French; empty states ("Aucun processus attaché — choisissez-en un").
- [ ] Basic shortcuts: `Ctrl+O` (choose a process), `Esc` (close a dialog), visible focus everywhere.
- [ ] Demo scenes with `MockMemory` (picker, modules, regions, read/write, empty state, error).
- [ ] PNG screenshots in `docs/screens/`.

### Tests
- [ ] Tests of the state logic (`app.rs`) without a window.
- [ ] List filtering/sorting unit-tested (pure functions).
- [ ] Scenes render with `--snap` without crashing.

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
