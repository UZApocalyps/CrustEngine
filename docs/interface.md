# Interface guide

The interface is the **heart of the product**: modern, smooth, pleasant, the opposite of the "2000s look" of Cheat Engine. It is built with [Rune](https://github.com/anomalyco/rune) (rendered by the graphics card) and its `rune-kit` components. This guide restates the principles of section 4 of the [specification](../SPEC.md) (in French).

## 1. Layout

```
┌───────────┬──────────────────────────────────────┐
│ Sidebar   │                                      │
│           │        Main area                     │
│ Process   │        (active tool)                 │
│ + tools   ├──────────────────────────────────────┤
│           │  Bottom panel: saved addresses       │
├───────────┴──────────────────────────────────────┤
│ Status bar                                       │
└──────────────────────────────────────────────────┘
```

- **Left sidebar**: the attached process (name, icon, PID, 32/64-bit) with a button to change it, then the navigation between tools (Scanner, Addresses, Memory, Pointers, Disassembler…). A tool that is not built yet **does not appear**.
- **Main area**: the active tool. For the scanner: form at the top, results table in the middle.
- **Bottom panel, resizable**: the list of saved addresses, visible whatever the tool.
- **Status bar**: attach status, number of results, duration of the last scan.

## 2. Style

- **Dark theme by default**, light theme available, **a single accent color**.
- **Monospace** for everything technical (addresses, values, bytes), normal font elsewhere.
- **Short, discreet animations** (panels appearing, value changing, "freeze" checkbox) using Rune's springs (`motion`). The system setting "reduce animations" is respected.
- **Highlighting of changes**: a value that changes is briefly highlighted, like a soft blink, so you can see at a glance what is moving.
- **Errors as notifications** (`Toast`), in French, clear, with an action when possible ("Relancer en administrateur"). Never a raw technical message.
- **Polished empty states**: "Aucun processus attaché — choisissez-en un", "Lancez un premier scan"… An empty screen must never look broken.

## 3. Responsiveness

- **Nothing long blocks the interface**: scanning, pointer search and region enumeration run in a background thread, with a progress bar and a "Cancel" button.
- **Refresh ≈ 10 times per second** of the visible values (results, saved addresses) thanks to Rune's "live" values, without rebuilding the whole view.
- **Virtualized tables**: only the visible rows are drawn, even with millions of results.

## 4. Keyboard

Everything is reachable with the keyboard, with a **visible focus**.

| Shortcut | Action |
|---|---|
| `Ctrl+O` | Choose a process |
| `Enter` | Run the scan / next scan |
| `Ctrl+N` | New scan |
| `Ctrl+Z` | Go back to the previous scan |
| `Space` | Freeze / unfreeze the selected address |
| `Del` | Remove the address |
| `F2` | Rename |

## 5. Visual check

Every important screen has a Rune **scene** fed with demo data (through `MockMemory`). A scene is rendered to a PNG image **without opening a window**, with the `--snap` and `--scene` options (and `--tree` to see the component tree). This makes it quick to check and review the interface.

At the end of each phase that touches the interface, the screenshots are placed in `docs/screens/` for approval.

## 6. Checklist before delivering a screen

- [ ] Renders correctly in dark **and** light theme.
- [ ] Empty state, loading state and error state are designed.
- [ ] No long operation on the interface thread.
- [ ] Fully navigable with the keyboard, visible focus.
- [ ] Discreet animations, can be turned off.
- [ ] A demo scene and a screenshot in `docs/screens/`.
- [ ] No business logic in the view (it lives in `crust-core`).
