# Phase 4 — Memory viewer

**Status:** ✅ Implemented (awaiting approval). Screenshots below and in [`docs/screens/`](../screens/).

## Goal

See and change raw memory around an address: virtualized hexadecimal view, inspection of the selected byte in all types, access from any address in the interface.

## Tasks

### Logic (`crust-core`, module `memview.rs`)
- [x] `read_masked`: reads a memory window that tolerates unreadable areas — every unreadable byte is `None` (shown `??`); after a failed read it skips to the next page, so a window costs at most one read per page.
- [x] `interpret`: bytes -> `i8` … `f64` (little-endian, reusing `Value::from_bytes`), plus `utf8_preview` / `utf16_preview`.
- [x] `parse_location`: `0x…`, bare hex, `module`, `module+offset`, `address+offset` (module names case-insensitive).
- [x] `region_at`, `hex_string`, `set_nibble`, `write_byte`.
- [x] Tests with `MockMemory`: read straddling two regions, unmapped hole, unreadable region, end of the address space, interpretation of known values, strings, address parsing.

### Interface (`crust-gui`)
- [x] `widgets/hex_view.rs`: address / 16 bytes / ASCII columns, monospace font, fixed geometry (also used to find the byte under the mouse).
- [x] Virtualized scrolling over the **whole region** (several GiB work: the position is an address, not a pixel offset): only the visible rows exist; mouse wheel, `PageUp`/`PageDown`, `Ctrl+Home`/`Ctrl+End`, draggable scroll bar.
- [x] Refresh ≈ 10 times per second (one read per refresh for the visible window, in a background thread); changed bytes briefly glow. Each on-screen cell is bound to fixed `LiveText` / `Live<Color>` / `Live<f32>` slots with stable keys, so a refresh never rebuilds the view.
- [x] Colours: null bytes dimmed, printable ASCII bytes in soft cyan (and their character in the text column), other bytes in normal text, unreadable `??` faint; cursor and selection in the cyan accent, mirrored in the ASCII column, cursor column and row highlighted.
- [x] Selection: click, drag, `Shift`+click, arrows (`Shift` extends), `Home`/`End`, `Esc` collapses it.
- [x] Keyboard editing: type two hex digits — the first is shown pending (`4_`), the second writes the byte through `crust-core` and moves to the next byte; `Esc` cancels. A write to a read-only area shows a `Toast`.
- [x] `Ctrl+C` copies the selected bytes in hex (`64 00 00 00`).
- [x] "Go to address" bar (accepts `module+offset`), with an inline error.
- [x] Region header: start – end, size, protection, type, module.
- [x] `views/memory.rs`: inspection panel (`i8` … `f64`, UTF-8, UTF-16) with live values; a pin button per row "Ajouter aux adresses gardées"; double-click a value to write a typed value at the cursor.
- [x] Context menu (right click) "Afficher en mémoire" / "Copier l'adresse" on any address: scan results, saved addresses (both use `results_table::address_el`), region start; plus buttons: "Mémoire" in the results header, "Afficher en mémoire" in Lire / écrire, double-click / `Enter` on a region. *(Modules: not wired yet.)*
- [x] "Mémoire" entry in the sidebar (`Ctrl+5`).
- [x] Demo scenes (`memoire-hexa`, `memoire-hexa-clair`, `memoire-hexa-edition`, `memoire-hexa-menu`) and screenshots.
- [x] Headless runtime tests: go to an address, edit a byte with the keyboard (and a refused write), selection + inspector + copy + typed edit + keep, "Show in memory" from a result (right click and button) and from Lire / écrire, 360 frames of wheel / keyboard / scroll-bar scrolling and theme switches while the bytes change every frame (paint-keep strict mode on), with the background thread running.

## Screenshots

| | |
|---|---|
| Hex view, 4 bytes selected — [`memoire-hexa.png`](../screens/memoire-hexa.png) | Light theme — [`memoire-hexa-clair.png`](../screens/memoire-hexa-clair.png) |
| Editing a byte (first digit typed) — [`memoire-hexa-edition.png`](../screens/memoire-hexa-edition.png) | Right click on a result — [`memoire-hexa-menu.png`](../screens/memoire-hexa-menu.png) |
| Real run on `test-target`: health set to 999 (`E7 03`) — [`memoire-hexa-essai-reel.png`](../screens/memoire-hexa-essai-reel.png) | |

![Memory viewer](../screens/memoire-hexa.png)

## How to run

```sh
cargo run -p crust-gui -- --demo                              # Ctrl+5, or right click an address
cargo run -p crust-gui -- --scene memoire-hexa --snap out.png
```

Real run (Windows, Git Bash): `cargo build -p crust-gui -p test-target && bash scripts/essai-reel-memoire.sh`.
The script starts `test-target`, attaches, opens the Memory tool (`Ctrl+5`), goes to the address of `vie`
printed by `p` (the view shows `64 00 00 00`), types `e7 03` (two bytes: `0x03E7` = 999), and `p` in
`test-target` must print 999.

Manual test: in `test-target` press `p`; in CrustEngine, `Ctrl+O` → `test-target` → `Enter`, `Ctrl+5`, paste
the address of `vie` → `Enter`: `64 00 00 00`. Type `e` `7` `0` `3`: `p` prints 999. Press `1` in
`test-target`: the byte that changes glows. From the Scanner, right click a result → **Afficher en mémoire**.

## Acceptance criterion

From a saved address (the health of `test-target`), "Show in memory" opens the hex view on the right address; changing a byte by hand changes the value in `test-target`; the bytes that move blink.

## Concepts to learn

- **Little-endian**: on x86, the least significant byte is stored first (`100` = `64 00 00 00`).
- **Hexadecimal**: base 16, a compact way to write bytes (`00` to `FF`).
- **Context menu** (Rune): `rune_kit::context_menu` around the main area, opened by `on_secondary_press` on any address.
- **Virtualized scrolling**: we only draw the visible window, even over a gigantic space.
- **Keyboard focus**: knowing which element receives the keys (the grid is `focusable` and has its own `on_key`).

## Risks and points of attention

- Not every address is readable: show `??` rather than an error.
- The refresh 10 times per second reads a single block per refresh, not byte by byte.
- Writing to a read-only area fails: clear message (`Toast`).
- The interpretation logic of `value.rs` is reused (`Value::from_bytes`, `ScanType::encode`).
