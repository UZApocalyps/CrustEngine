<p align="center"><img src="assets/brand/banner.svg" alt="CrustEngine" width="100%"></p>

<h1 align="center">CrustEngine</h1>

<p align="center">A modern memory scanner for Windows, written in Rust, with a polished interface.</p>

<p align="center">
  <b>Language:</b> Rust stable &nbsp;·&nbsp;
  <b>Platform:</b> Windows 10/11 x64 &nbsp;·&nbsp;
  <b>License:</b> to be decided
</p>

---

## Overview

CrustEngine is a tool that lets you:

- attach to a running program;
- search for values in its memory and narrow down the results scan after scan;
- read, change and "freeze" (lock) values;
- find pointer chains that lead to a value, so it can be found again after the program restarts;
- later: search for byte patterns and disassemble code.

It is the equivalent of Cheat Engine, but with a modern, smooth and pleasant interface, built with [Rune](https://github.com/anomalyco/rune), a native UI framework for Rust.

### Who is it for?

For anyone who wants to **learn**: Rust, the Windows APIs, how program memory works, reverse engineering and interface design. The tool is meant for modifying **single-player games** or **your own programs**.

### Out of scope

These things will **not** be done:

- bypassing or hiding the tool from an anti-cheat (no kernel driver, no detection evasion);
- any network or multiplayer feature;
- DLL injection into third-party processes.

Only use CrustEngine on programs that belong to you or on single-player games without anti-cheat.

## Progress

The project moves forward **phase by phase**. We only go to the next phase after the current one is approved.

| Phase | Content | Status | Documentation |
|---|---|---|---|
| 1 | Process access (library + CLI) | ✅ Done, waiting for approval | [phase 1](docs/roadmap/phase-1-process-access.md) |
| 2 | UI foundations (Rune) | ✅ Done | [phase 2](docs/roadmap/phase-2-ui-foundations.md) |
| 3 | Scanner | ✅ Done, waiting for approval | [phase 3](docs/roadmap/phase-3-scanner.md) |
| 4 | Memory viewer | ✅ Done, waiting for approval | [phase 4](docs/roadmap/phase-4-memory-viewer.md) |
| 5 | Pointers | ✅ Done, waiting for approval | [phase 5](docs/roadmap/phase-5-pointers.md) |
| 6 | Advanced tools (AOB, disassembler, debugging, patching) | ⏳ To do | [phase 6](docs/roadmap/phase-6-advanced-tools.md) |
| 7 | Scripts (optional) | ⏳ To do | [phase 7](docs/roadmap/phase-7-scripts.md) |

## Quick start

### Requirements

- Windows 10 or 11, 64-bit.
- [Rust stable](https://rustup.rs/) (target `x86_64-pc-windows-msvc`).
- The **Visual Studio Build Tools** ("Desktop development with C++" component), needed for the MSVC linker.

### Build

```powershell
cargo build
```

### Run the test target program

`test-target` is a small program that holds known values (health, speed, gold, name). It lets you test without touching a real game.

```powershell
cargo run -p test-target
```

It prints its PID and the address of each value. It reads its commands line by line (type the command, then press Enter): `1` loses 7 HP, `2` gains 250 gold, `3` doubles the speed, `p` prints everything again, `q` quits.

### Use the `crust` CLI

In a **different** terminal (the first one stays busy running `test-target`):

```powershell
# List processes (with an optional filter on the name)
cargo run -p crust-cli -- ps
cargo run -p crust-cli -- ps --filter test-target

# Loaded modules (the process can be given by PID or by name)
cargo run -p crust-cli -- modules 12345
cargo run -p crust-cli -- modules test-target

# Memory regions (writable ones by default)
cargo run -p crust-cli -- regions test-target
cargo run -p crust-cli -- regions test-target --all-protections --exec --no-image

# Read the health (address printed by `p` in test-target)
cargo run -p crust-cli -- read test-target 0x1F2A3B4C i32

# Set it to 999
cargo run -p crust-cli -- write test-target 0x1F2A3B4C i32 999
```

Pointers (phase 5):

```powershell
# Pointer chains to the health, saved to a JSON file
cargo run -p crust-cli -- ptrscan test-target 0x1F2A3B4C --depth 5 --max-offset 0x1000 -o ptrs.json
# After restarting test-target: keep the chains that still reach the new address (or value)
cargo run -p crust-cli -- ptrfilter test-target ptrs.json --address 0x2B3C4D5E
cargo run -p crust-cli -- ptrfilter test-target ptrs.json --value 100 --type i32
# Resolve a chain level by level
cargo run -p crust-cli -- ptrread test-target '"test-target.exe"+0x30200 -> +0x0 -> +0x18 -> +0x0'
```

Accepted types: `u8 i8 u16 i16 u32 i32 u64 i64 f32 f64`. The binary is called `crust`; after `cargo build`, you can find it in `target\debug\crust.exe`.

### Administrator rights and antivirus

- To attach to some programs, you must run the terminal **as administrator**. Otherwise, `OpenProcess` answers "access denied" (the tool then shows a clear error).
- **Windows Defender** may flag the built binaries, because they read and write the memory of other programs. If that happens, add an exclusion for the project's `target\` folder.

## Repository layout

```
CrustEngine/
├── Cargo.toml          # workspace
├── SPEC.md             # full specification (the reference)
├── CONTRIBUTING.md     # contribution rules
├── assets/brand/       # logo and banner
├── docs/               # documentation (see below)
└── crates/
    ├── crust-core/     # library: all the logic, no dependency on Rune
    ├── crust-cli/      # command-line tool `crust`
    ├── test-target/    # target program for manual tests
    └── crust-gui/      # Rune interface (scanner, saved addresses, modules, regions…)
```

## Development

```powershell
cargo test
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all -- --check
```

See [CONTRIBUTING.md](CONTRIBUTING.md) for the rules.

## Documentation

- [Documentation index](docs/README.md)
- [Architecture](docs/architecture.md)
- [Interface guide](docs/interface.md)
- [Roadmap](docs/roadmap/phase-1-process-access.md) (one page per phase)
- [Glossary](docs/glossary.md)
- [Specification](SPEC.md) (in French)
