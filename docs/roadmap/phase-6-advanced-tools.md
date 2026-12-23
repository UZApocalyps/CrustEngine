# Phase 6 — Advanced tools

**Status:** ⏳ To do.

## Goal

Four tools to go further in reverse engineering: AOB scan, disassembler, "What writes to this address?" and code patching.

## Tasks

### AOB scan (`aob.rs`)
- [ ] Pattern parsing (`48 8B ?? ?? 89 05`) into bytes + mask; clear errors on an invalid pattern.
- [ ] Search in all readable regions or limited to one module; block reading with overlap.
- [ ] Parallelism (`rayon`), progress, cancellation.
- [ ] Tests with `MockMemory`: wildcards, pattern straddling two blocks, no result.
- [ ] Interface: pattern field, module choice, results table, "Show in memory" / "Disassemble here".

### Disassembler (`iced-x86`)
- [ ] `disasm.rs` module in `crust-core`: decode N instructions from an address (Intel syntax), in 32 or 64-bit.
- [ ] Handle unreadable bytes and invalid instructions.
- [ ] Detection of jump/call targets for navigation.
- [ ] Tests: known byte sequences -> expected text.
- [ ] Interface: `views/disassembler.rs`, syntax highlighting (mnemonic, registers, numbers, addresses), follow a jump, go back (history), virtualized scrolling.

### "What writes to this address?"
- [ ] `debug.rs` module: attach (`DebugActiveProcess`), `WaitForDebugEvent` loop in a dedicated thread.
- [ ] Set DR0–DR3 on **all** threads (`GetThreadContext` / `SetThreadContext`), handle new threads.
- [ ] On each hardware breakpoint exception: record the faulting instruction and the registers, count the accesses, then resume (`ContinueDebugEvent`).
- [ ] Clean detach: clear the registers, `DebugActiveProcessStop`, without crashing the target.
- [ ] Access types: write, read/write; sizes 1, 2, 4, 8 bytes.
- [ ] Interface: list of instructions with a live-updated counter, "Stop" button, "Disassemble here".
- [ ] Documented manual tests on `test-target` (the API part cannot be tested with `MockMemory`).

### Code patching
- [ ] Replace instructions with NOPs (`0x90`) using `VirtualProtectEx`, then restore the protection.
- [ ] Save the original bytes so they can be restored.
- [ ] Interface: "NOP" button from the disassembler or from the list of writes, "patched" indicator, "Restore" button.
- [ ] Tests: computation of the replacement and restore bytes with `MockMemory`.

### Cross-cutting
- [ ] Demo scenes and screenshots in `docs/screens/`.

## Acceptance criterion

On `test-target`: find a known instruction by AOB, see in the disassembler the code around the health write, identify with "What writes…?" the instruction that changes it, replace it with NOPs (the health no longer goes down), then restore.

## Concepts to learn

- **Wildcards (`??`)**: bytes that are accepted whatever they are in a pattern.
- **Disassembling**: turning bytes into readable instructions.
- **Debug registers (DR0–DR3)**: the CPU watches up to 4 addresses.
- **Windows debugger**: `DebugActiveProcess` + `WaitForDebugEvent`: Windows tells us about the target's exceptions.
- **Thread context**: a copy of a thread's registers, which we can read and change.
- **`VirtualProtectEx`**: changes the rights of a region (needed to write into code).
- **NOP**: the "do nothing" instruction (`0x90`).

## Risks and points of attention

- A debugger that is badly detached can leave the target frozen or make it close: always clean up.
- Attaching a debugger can fail on protected processes; do not try to get around it.
- A NOP over a multi-byte instruction must cover exactly its length.
- Code that modifies itself or is recompiled on the fly: the patch can disappear.
- New `unsafe` code: keep it in `platform/windows.rs` (or a submodule of `platform/`).
