# Phase 5 — Pointers

**Status:** ⏳ To do.

## Goal

Find a value again even after the program restarts, thanks to pointer chains that start from a module. Two parts: "pointer" addresses in the list, and automatic chain search.

## Tasks

### Pointer address (`pointer.rs`, `table.rs`)
- [ ] `PointerPath` structure: base (`module+offset` or raw address) + list of offsets.
- [ ] Resolution: read the pointer at each level, add the offset; recomputed at every read.
- [ ] Handle level errors (null pointer, unreadable area) by telling which level failed.
- [ ] Adapt to the architecture (4- or 8-byte pointers).
- [ ] JSON save of pointer addresses.
- [ ] Tests with `MockMemory`: simple chain, multi-level chain, null pointer.

### Pointer search
- [ ] Reverse map "pointer value → addresses that contain it" built **once**.
- [ ] Walk back from the target (BFS or DFS) with a maximum depth (5 by default) and a maximum offset (`0x1000` by default).
- [ ] Only keep the chains that start from a static module.
- [ ] Run as a background task with progress and cancellation.
- [ ] Limit on results and on memory used.
- [ ] Filtering after a restart: keep the chains that still point to the right value.
- [ ] Tests with `MockMemory`: known pointer graph, expected results, filtering.
- [ ] CLI: `ptrscan` and `ptrfilter` commands to test without an interface.

### Interface (`crust-gui`)
- [ ] Visual chain editor: each level with its computed intermediate address, add/remove levels.
- [ ] `views/pointers.rs`: form (target, depth, max offset), progress, `Cancel`.
- [ ] Table of the chains found (`module+offset → [+off1] → … → target`), sorting, copy.
- [ ] "Add to list" and "Filter after restart" actions.
- [ ] Demo scenes and screenshots in `docs/screens/`.

## Acceptance criterion

I find a pointer chain to the health of `test-target`; I restart `test-target`; the chain still points to the health.

## Concepts to learn

- **Pointer**: a value that holds the address of other data.
- **Static address**: an address that is fixed relative to a module (`game.exe+0x1234`), unlike the heap.
- **ASLR**: Windows moves the modules at each launch; this is why we use `module+offset`.
- **BFS / DFS**: breadth-first / depth-first walk of a graph.
- **Reverse map**: a table that quickly answers "who points to this address?".

## Risks and points of attention

- Combinatorial explosion: strict limits (depth, offset, number of results) and cancellation.
- Memory: the reverse map of a big game can be huge; watch the usage.
- The chains found are numerous: filtering after a restart is essential.
- `test-target` has the `Game → Player → fields` chain on purpose for this test; its heap allocations change at each launch.
