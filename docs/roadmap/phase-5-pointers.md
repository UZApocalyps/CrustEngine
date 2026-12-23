# Phase 5 — Pointers

**Status:** ✅ Implemented (awaiting approval). Screenshots below and in [`docs/screens/`](../screens/).

## Goal

Find a value again even after the program restarts, thanks to pointer chains that start from a module. Two parts: "pointer" addresses in the list, and automatic chain search.

## Tasks

### Pointer address (`pointer.rs`, `table.rs`)
- [x] `PointerPath` structure: base (`module+offset` or raw address) + list of offsets (`i64`, negative allowed).
- [x] Text syntax, documented at the top of `pointer.rs` and tested both ways:
  `"test-target.exe"+0x30200 -> +0x0 -> +0x18 -> -0x8`. The quotes are optional when the name has no `+`
  and no `->`; `→` is accepted for `->`; offsets are hexadecimal (`0x` optional). A short display form is
  used by the interface: `test-target.exe+0x30200 → 0 → 18 → 0`. In JSON a path is stored as this text.
- [x] Resolution: read the pointer at each level, add the offset; the detail of every level is returned
  (address read, pointer read, next address).
- [x] Level errors (null pointer, unreadable area, missing module) tell which level failed
  (0 = base, `k` = `k`-th offset).
- [x] 4- or 8-byte pointers (`pointer_size(arch)`: 4 for a 32-bit WOW64 process).
- [x] `table.rs`: a saved address can be a pointer (`TableEntry::pointer`); its address is resolved again at
  every read, write and freeze tick (`FreezeTarget::Pointer` in `freeze.rs`). JSON: optional `"pointer"`
  field; old tables load unchanged.
- [x] Tests with `MockMemory`: multi-level chain, positive and negative offsets, null pointer, unreadable
  level, missing module, 32-bit pointers, table entry that follows a moved object, freeze that follows it.

### Pointer search
- [x] Reverse map "pointer value → addresses that contain it" built **once**, in parallel (rayon, one task per
  64 KiB block): every aligned value of the readable (writable by default) regions that falls inside a valid
  region, sorted by value so "who points into `[N - max_offset, N]`?" is a range lookup.
- [x] Walk back from the target (breadth first) with a maximum depth (5 by default) and a maximum offset
  (`0x1000` by default), keeping the shortest distance of every address to the target.
- [x] Only keep the chains that start from a static module; they are enumerated depth by depth (all chains of
  1 pointer, then 2…) and only through addresses that can still reach the target: no wasted work, and the
  result limit only cuts the deepest chains.
- [x] Background task with progress and cancellation (`ScanControl`, reused from the scanner).
- [x] Limits on results (10 000), on the map size (16 M entries ≈ 256 MiB) and on the visited addresses.
- [x] Results saved as JSON (`PointerScanResults`), to filter after a restart.
- [x] Filtering after a restart: keep the chains that still lead to the new address, or to the expected value.
- [x] Tests with `MockMemory`: known pointer graph, depth / offset / result / memory limits, negative offsets,
  cycles, cancellation, filtering after a simulated restart (module and heap moved), JSON.
- [x] CLI: `ptrscan`, `ptrfilter` and `ptrread` commands to test without an interface.

### Interface (`crust-gui`)
- [x] "Pointeurs" tool in the sidebar (`Ctrl+6`), two modes: **Recherche** and **Éditeur**.
- [x] `views/pointers.rs`: form (target address — also `module+offset` —, depth, max offset, negative
  offsets), progress bar bound to a live value, `Annuler` (or `Échap`), `Entrée` starts.
- [x] Virtualized table of the chains: depth, base (`module` + offset), offsets as chips, live final address
  and live value (type chosen in the header); sort by depth.
- [x] "Garder" (or double click) adds the chain to the saved addresses; "Éditer" opens it in the editor.
- [x] Save / load the chains (JSON) and **filter** them after a restart: re-attach, then filter by the new
  address or by the expected value.
- [x] Right click on any address (scan results, saved addresses, memory view) → "Rechercher les pointeurs"
  opens the tool with the target filled in.
- [x] Visual chain editor: base + editable offsets (add / remove levels); every level shows, live, the
  address read, the pointer read and the next address; errors in soft red; final address and live value;
  "Ajouter aux adresses gardées"; pasting a whole path into the base splits it into the fields.
- [x] Saved addresses: pointer entries show their path and their live resolved address; freezing works (the
  freeze thread resolves the chain at every tick).
- [x] Demo scenes and screenshots (dark + light).
- [x] Headless runtime tests: search → results → keep → freeze (and the freeze follows the moved object),
  cancellation (button and `Échap`), save → simulated restart → load → filter by value and by address,
  editor (live levels, add / remove, invalid offset, pasted path, missing module, keep), right click →
  search, `Ctrl+6`.

## Screenshots

| | |
|---|---|
| Results — [`pointeurs.png`](../screens/pointeurs.png) | Search running — [`pointeurs-recherche.png`](../screens/pointeurs-recherche.png) |
| Filter after a restart — [`pointeurs-filtre.png`](../screens/pointeurs-filtre.png) | Chain editor — [`pointeurs-editeur.png`](../screens/pointeurs-editeur.png) |
| Saved pointer, frozen — [`pointeurs-gardes.png`](../screens/pointeurs-gardes.png) | Light theme — [`pointeurs-clair.png`](../screens/pointeurs-clair.png) |

![Pointer search](../screens/pointeurs.png)

![Chain editor](../screens/pointeurs-editeur.png)

## How to run

```sh
cargo run -p crust-gui -- --demo                         # Ctrl+6, or right click an address
cargo run -p crust-gui -- --scene pointeurs --snap out.png
```

Real run (Windows, Git Bash): `cargo build -p crust-cli -p test-target && bash scripts/essai-reel-pointeurs.sh`.
The script starts `test-target`, reads the address of `vie` (`p`), searches the chains (`crust ptrscan`) and
saves them, kills and restarts `test-target`, filters the saved chains by the new address then by the value
100 (`crust ptrfilter`), resolves the chain that starts from `test-target.exe` (`crust ptrread`): it gives the
new address of the health and reads 100, then 93 after `1`, like `p`. Key output of a run:

```
PID 527976, vie @ 0x127b4294b20
10000 chaîne(s) (limite atteinte) en 0.07 s (carte : 2687 pointeurs, 1726 adresses visitées)
PID 529116, vie @ 0x1b490534b70 (avant : 0x127b4294b20)
8559 chaîne(s) gardée(s) sur 10000
chaîne retenue : "test-target.exe"+0x30200 -> +0x0 -> +0x18 -> +0x0
après « 1 » : "test-target.exe"+0x30200 -> +0x0 -> +0x18 -> +0x0 = 93 @ 0x1b490534b70
RÉUSSI : après redémarrage, la chaîne pointe toujours vers la vie
```

`test-target` now has a global `static GAME: AtomicPtr<Game>` (no `unsafe`): it lives in the `.data` section of
`test-target.exe` and is the start of the stable chain `GAME → Game.player (+0) → Player.vie (+0x18) → vie (+0)`.

Manual test in the interface: start `test-target`, `p`; in CrustEngine `Ctrl+O` → `test-target`; find the health
with the Scanner, right click its address → **Rechercher les pointeurs** → **Rechercher**; select the chain
`test-target.exe+… → 0 → 18 → 0` → **Garder**, and save the chains (disk icon). Quit and restart
`test-target`, re-attach (`Ctrl+O`), load the chains (folder icon), **Filtrer** by value `100`: the chain is still
there and its value follows `1` in `test-target`. In the saved addresses, the pointer entry shows the new
resolved address; freeze it and press `1`: the health stays.

## Acceptance criterion

I find a pointer chain to the health of `test-target`; I restart `test-target`; the chain still points to the health.

## Concepts to learn

- **Pointer**: a value in memory that holds the address of other data (8 bytes in a 64-bit process, 4 in a
  32-bit one). `Box<Player>` in Rust is a pointer to a `Player` on the heap.
- **Pointer chain**: start from a fixed place, read the pointer there, add an offset (the position of a field
  inside the object), read again… until the value. `test-target.exe+0x30200 → 0 → 18 → 0` means: read the
  pointer at `test-target.exe+0x30200` (the `Game`), add 0 and read (the `Player`), add `0x18` and read (the
  `Box<i32>` of the health), add 0: that is the health.
- **Static module address**: an address inside a loaded module (`.exe` or `.dll`), written `module+offset`. The
  global variables of a program live there, at the same offset at every launch — unlike the heap, where
  objects get a new address every time.
- **ASLR** (Address Space Layout Randomization): Windows loads modules at a random base and gives the heap random
  addresses, so raw addresses change. A module's base changes at each boot (and for every module of a fresh
  process when the system decides so); the heap changes at every launch. `module+offset` plus offsets is
  stable; raw addresses are not.
- **Reverse map**: a table sorted by pointer value that quickly answers "who points into this range?".
- **BFS / DFS**: breadth-first (the walk back from the target, level by level) and depth-first (the enumeration of
  the chains from each static address).

## Risks and points of attention

- Combinatorial explosion: strict limits (depth, offset, number of results) and cancellation. Even on the tiny
  `test-target` there are thousands of valid chains (through `ntdll.dll` heap structures): filtering after a
  restart is what makes the result useful.
- Memory: the reverse map is limited (16 M entries); by default only writable regions are indexed.
- A chain can survive a restart by chance and break later (other heap layout): filter after several restarts.
