# Phase 1 — Process access

**Status:** ✅ Implemented — waiting for approval (manual test procedure below).

## Goal

Lay the foundations: list the processes, attach to one of them, read and write its memory, list its modules and its regions. All of it in the `crust-core` library, with a minimal CLI to check it.

## Tasks

### Workspace and test target
- [x] Create the Cargo workspace (`Cargo.toml`, `crates/`), edition 2021.
- [x] Create `test-target`: values `vie` (i32, 100), `vitesse` (f32, 1.5), `or` (i64, 5000), `nom` (String), chain `Game` → `Player` → fields, menu `1` / `2` / `3` / `p` / `q`.
- [x] Make it print the PID and the address of each value.

### `crust-core` library
- [x] `error.rs`: `Error` type with `thiserror` (including `AccessDenied { pid }`).
- [x] `platform/mod.rs`: `ProcessMemory` trait, `MemoryRegion`, `Protection` (decoding of `PAGE_*`), `RegionKind`, `RegionState`.
- [x] `platform/windows.rs`: the only file with `unsafe`, every block commented with `// SAFETY:`.
- [x] Handle closed automatically (`Drop` on `OwnedHandle`).
- [x] `process.rs`: `list_processes` (PID, name, 32/64-bit architecture).
- [x] Opening by PID (`open_by_pid`) and by name (`open_by_name`) with `PROCESS_VM_READ | VM_WRITE | VM_OPERATION | QUERY_INFORMATION`.
- [x] Module list (`modules()`: name, base, size, path).
- [x] `value.rs`: `ValueType` (`u8` … `f64`), `Value`, `parse_address`, bytes <-> value conversion.
- [x] Typed reading and writing (`read_value`, `write_value`).
- [x] `region.rs`: `RegionFilter` and `filter_regions` (writable by default, option for executable, `Image` / `Mapped` / `Private` filters, `PAGE_GUARD` and `PAGE_NOACCESS` excluded, `MEM_COMMIT` only).
- [x] Region listing with `VirtualQueryEx`.
- [x] `MockMemory` (tests) to simulate several regions.

### `crust` CLI
- [x] `crust ps [--filter TEXT]`
- [x] `crust modules <PID|NAME>`
- [x] `crust regions <PID|NAME> [--all-protections] [--exec] [--no-image] [--no-mapped] [--no-private]`
- [x] `crust read <PID|NAME> <ADDRESS> <TYPE>`
- [x] `crust write <PID|NAME> <ADDRESS> <TYPE> <VALUE>`
- [x] Clear error message in French, exit code 1.

### Tests and quality
- [x] Unit tests: protection decoding, region filters, value parsing, reading/writing with `MockMemory`.
- [ ] Manual approval by the author (see below).

## Acceptance criterion

With the CLI, I open `test-target`, read the health at the address printed by `p`, set it to 999, and `test-target` really prints 999.

## Manual test procedure

1. Terminal A:
   ```powershell
   cargo run -p test-target
   ```
   Note the PID and the address from the line `vie (i32) = 100 @ 0x...`.
2. Terminal B (as administrator if you get "access denied"):
   ```powershell
   cargo run -p crust-cli -- ps --filter test-target
   cargo run -p crust-cli -- modules test-target
   cargo run -p crust-cli -- regions test-target
   cargo run -p crust-cli -- read test-target <HEALTH_ADDRESS> i32
   cargo run -p crust-cli -- write test-target <HEALTH_ADDRESS> i32 999
   cargo run -p crust-cli -- read test-target <HEALTH_ADDRESS> i32
   ```
   The first read must print `= 100`, the second `= 999`.
3. In terminal A, type `p` then Enter: the health shown must be **999**.
4. Also try `f32` for the speed and `i64` for the gold. Type `1`: the health goes down to 992.
5. Error case: `crust read test-target 0x10 i32` must answer with a clear error, without crashing.

## Concepts to learn

- **Handle**: a number given by Windows to refer to an open process; it must be closed (`CloseHandle`).
- **`OpenProcess`**: asks Windows for a handle with specific rights on a process.
- **`ReadProcessMemory` / `WriteProcessMemory`**: read from / write to the memory of another process.
- **`VirtualQueryEx`**: describes a memory region (size, protection, state, type).
- **Page protection**: R/W/X rights of a region; `GUARD` and `NOACCESS` must be avoided.
- **Toolhelp** (snapshot): API that lists processes and modules.
- **`Drop`** (Rust): code that runs automatically when an object goes away, ideal for closing a handle.

## Risks and points of attention

- Access denied on some processes (system, protected): this is normal, a clear message is expected.
- Windows Defender may flag the binaries: exclude `target\`.
- Heap addresses change each time `test-target` is launched.
- 32-bit processes (WOW64): the architecture is detected, but full support is a bonus.
- A region can disappear between the listing and the read: a failed read must not crash the tool.
