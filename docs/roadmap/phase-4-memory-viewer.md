# Phase 4 — Memory viewer

**Status:** ⏳ To do.

## Goal

See and change raw memory around an address: virtualized hexadecimal view, inspection of the selected byte in all types, access from any address in the interface.

## Tasks

### Logic (`crust-core`)
- [ ] Function to read a memory window (a page around an address) that tolerates unreadable areas ("unknown" bytes `??`).
- [ ] Interpretation function: bytes -> `i8` … `f64`, string, little-endian.
- [ ] Tests with `MockMemory`: read straddling two regions, unmapped area, interpretation of known values.

### Interface (`crust-gui`)
- [ ] `widgets/hex_view.rs`: address / bytes / ASCII text columns, monospace font.
- [ ] Smooth and virtualized scrolling (addresses spanning several GiB without loading everything).
- [ ] Refresh ≈ 10 times per second; changed bytes briefly highlighted.
- [ ] Selection (click, arrows, range) and highlighting of the matching byte in the text column.
- [ ] Keyboard editing: type two hex digits, immediate write, cancel with `Esc`.
- [ ] "Go to address" bar (accepts `module+offset`).
- [ ] `views/memory.rs`: inspection panel with all types (`i8` … `f64`, string) and an "Add to list" button.
- [ ] Context menu (right click) "Show in memory" on any address (results, saved addresses, modules, regions).
- [ ] "Memory" entry in the sidebar.
- [ ] Demo scenes (`MockMemory`) and screenshots in `docs/screens/`.

## Acceptance criterion

From a saved address (the health of `test-target`), "Show in memory" opens the hex view on the right address; changing a byte by hand changes the value in `test-target`; the bytes that move blink.

## Concepts to learn

- **Little-endian**: on x86, the least significant byte is stored first (`100` = `64 00 00 00`).
- **Hexadecimal**: base 16, a compact way to write bytes (`00` to `FF`).
- **Context menu** (Rune): menu on right click.
- **Virtualized scrolling**: we only draw the visible window, even over a gigantic space.
- **Keyboard focus**: knowing which element receives the keys.

## Risks and points of attention

- Not every address is readable: show `??` rather than an error.
- The refresh 10 times per second must read a single block per frame, not byte by byte.
- Writing to a read-only area fails: clear message (`Toast`).
- Avoid duplicating the interpretation logic of `value.rs`: reuse it.
