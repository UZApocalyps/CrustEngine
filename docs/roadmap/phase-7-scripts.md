# Phase 7 — Scripts (optional)

**Status:** ⏳ To do (optional).

## Goal

Automate with Rhai scripts: read/write memory, search for patterns, switch features on, with an editor built into the interface.

We use **Rhai** and not the "rune" scripting language, to avoid confusion with the Rune interface framework.

## Tasks

### Script engine (`crust-core`)
- [ ] `script.rs` module: Rhai engine with limits (number of operations, depth) to avoid infinite loops.
- [ ] Exposed functions: `read_i32(addr)`, `write_i32(addr, v)`, other types (`u8` … `f64`), `aob_scan(pattern)`, `module_base(name)`, `sleep(ms)`, `log(msg)`.
- [ ] Scripts go through the `ProcessMemory` trait (so they can be tested with `MockMemory`).
- [ ] Run in a background thread, with cancellation.
- [ ] Script errors with line and message in French.
- [ ] Tests: example scripts against `MockMemory`.

### Table integration
- [ ] `table.rs`: named scripts in the JSON table (can be enabled/disabled).
- [ ] Enable = start, disable = stop cleanly.
- [ ] JSON round-trip tests.

### Interface
- [ ] `views/scripts.rs`: list of scripts with an enable switch.
- [ ] Code editor from `rune-kit`: highlighting, line numbers, saving.
- [ ] Output console (`log`, errors).
- [ ] Shortcut to start/stop a script.
- [ ] Demo scenes and screenshots in `docs/screens/`.

### CLI
- [ ] `crust run script.rhai --target <PID|NAME>` command.

## Acceptance criterion

A Rhai script that freezes the health of `test-target` at 100 can be enabled and disabled from the interface, is saved in the table, and reloads correctly.

## Concepts to learn

- **Rhai**: a small scripting language for Rust, easy to embed.
- **Exposed native function**: a Rust function that the script can call.
- **Engine limits**: protection against a script that never ends.
- **Code editor component** (`rune-kit`): a text area with highlighting.

## Risks and points of attention

- A script can write to memory: only load trusted scripts, and say so in the interface.
- An infinite loop must never block the interface.
- Keep the script API small and stable: it becomes a contract.
- Optional phase: only start it after the previous ones are approved.
