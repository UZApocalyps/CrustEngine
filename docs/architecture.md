# Architecture

## Overview

CrustEngine is a **Cargo workspace**: several small projects (crates) that share the same repository.

| Crate | Role | Status |
|---|---|---|
| `crust-core` | Library: **all** the logic (processes, regions, values, scanning…). Never depends on Rune. | Phase 1 done |
| `crust-cli` | Command-line tool `crust`, for debugging, testing and automation. | Phase 1 done (`ps`, `modules`, `regions`, `read`, `write`) |
| `test-target` | Small target program for manual tests. | Done |
| `crust-gui` | Main application, Rune interface. This is the product. | Phase 2 |

## Diagram

```mermaid
flowchart TD
    GUI["crust-gui (Rune)<br/>views, widgets, theme"] --> CORE
    CLI["crust-cli<br/>crust command"] --> CORE
    subgraph CORE["crust-core (library)"]
        PROC["process.rs<br/>processes, modules"]
        REG["region.rs<br/>regions, filters"]
        VAL["value.rs<br/>types, input, bytes"]
        PLAT["platform/mod.rs<br/>ProcessMemory trait"]
        WIN["platform/windows.rs<br/>unsafe + Windows API"]
        PROC --> PLAT
        REG --> PLAT
        VAL --> PROC
        PLAT --> WIN
    end
    WIN --> OS[("Windows<br/>kernel32 / psapi")]
    OS --> TARGET["Target process<br/>(e.g. test-target)"]
```

Text version:

```
crust-gui ─┐
           ├─> crust-core ─> platform::windows ─> Windows API ─> target process
crust-cli ─┘     (logic)      (only unsafe)
```

## The `ProcessMemory` trait

All the logic goes through this trait (defined in `crust-core/src/platform/mod.rs`):

```rust
pub trait ProcessMemory: Send + Sync {
    fn regions(&self) -> Result<Vec<MemoryRegion>>;
    fn read(&self, address: usize, buf: &mut [u8]) -> Result<usize>;
    fn write(&self, address: usize, data: &[u8]) -> Result<()>;
}
```

Why? Because the logic (scanning, pointers…) does not know whether it is talking to a real process or to a **fake memory held in RAM**. This makes it possible to:

- **test** without Windows or a real process (`MockMemory`, used in the tests);
- show **demo scenes** in the interface without an attached process;
- replace the Windows implementation later if needed.

`Send + Sync` means the object can be shared between threads, which is essential to scan in parallel and to freeze values in the background.

## Separation of logic and interface

- `crust-core` knows nothing about the interface. It does not depend on Rune.
- `crust-gui` only **calls** `crust-core` and displays the result: no scan logic in the views.
- `crust-cli` is a second "client" of the same library; it proves that the logic can be used without an interface.

Benefit: we can test the core without a window, and change the interface without rewriting the logic.

## The `unsafe` rule

Rust guarantees memory safety, except inside `unsafe` blocks. Calling the Windows API (`ReadProcessMemory`, `VirtualQueryEx`…) requires them.

Project rule: **`unsafe` only in `crates/crust-core/src/platform/windows.rs`.** Every block has a `// SAFETY:` comment explaining why it is correct. All the rest of the code is safe Rust.

(Notable exception: `test-target` uses `read_volatile` to force a re-read from memory; it is a test program, not the library.)

## Data flow

Example: "read the health of the target program".

1. The user gives a PID (or a name) and an address, through the CLI (and through the interface from phase 2).
2. `process.rs` opens the process (`open_by_pid` / `open_by_name`) and gets a `Process` that owns the **handle**; it is closed automatically at the end (`Drop`).
3. `value.rs` parses the input (`parse_address`, `ValueType::parse`).
4. `read_value` asks `ProcessMemory::read` to read `ValueType::size()` bytes.
5. `platform/windows.rs` calls `ReadProcessMemory`.
6. `Value::from_bytes` turns the bytes into a typed value, shown on screen.

For writing, the path is the same in reverse (`Value::to_bytes` then `ProcessMemory::write`).

From phase 3, long operations (scanning, pointer search) will run in **background threads** and send their progress to the interface through messages; the interface never blocks.

## Error handling

- `crust-core`: `thiserror` (type `Error`, `Result` in `error.rs`).
- Binaries (`crust-cli`, `crust-gui`): `anyhow`, with readable context in French.
- No `unwrap()` outside of tests.

## Modules of `crust-core`

| Module | Content | Phase |
|---|---|---|
| `platform/mod.rs` | `ProcessMemory` trait, `MemoryRegion`, `Protection` | 1 |
| `platform/windows.rs` | Windows implementation (processes, modules, read/write) | 1 |
| `process.rs` | Process list, opening, modules, `read_value` / `write_value` | 1 |
| `region.rs` | `RegionFilter` and `filter_regions` | 1 |
| `value.rs` | `ValueType`, `Value`, `parse_address` | 1 |
| `error.rs` | `Error` type | 1 |
| `scan.rs`, `freeze.rs`, `table.rs` | Scanner, freezing, saving | 3 |
| `pointer.rs` | Pointer chains | 5 |
| `aob.rs` | Byte patterns | 6 |
