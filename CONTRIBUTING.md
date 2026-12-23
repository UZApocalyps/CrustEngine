# Contributing to CrustEngine

This is a learning project: clarity matters more than ceremony. Please follow these few rules.

## Before proposing a change

Run these three commands; they must all pass:

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test
```

## Code conventions

- **Format**: `cargo fmt` (default settings).
- **Clippy**: zero warnings (`-D warnings`).
- **Tests**: any logic that does not depend on Windows (comparisons, filters, input parsing) has unit tests, using `MockMemory` when some memory is needed.
- **No `unwrap()` or `expect()`** outside of tests. Use `?` and clear errors.
- **Errors**: `thiserror` in `crust-core`, `anyhow` in the binaries.
- **`unsafe`**: only in `crates/crust-core/src/platform/windows.rs`. Every block has a `// SAFETY:` comment explaining why it is correct.
- **Separation**: `crust-core` never depends on Rune; the interface contains no scan logic.
- **Language**: documentation (README, `docs/`) is in **English**. Code comments, error messages and UI text are in French for now (the UI targets a French-speaking user first). Identifiers: your choice, as long as they are consistent with what exists.

## Commits

- Messages **in French**, in the imperative or present tense, short and precise (e.g. "Ajoute la commande `regions` à la CLI").
- **Never sign a commit in the name of an AI** (no `Co-Authored-By` of an assistant, no mention of automatic generation).
- One commit = one coherent change.

## Phases

We work phase by phase. We do not start the next one before the previous one is approved (see [the roadmap](docs/README.md)).

## Scope

Proposals that are out of scope (anti-cheat bypass, network/multiplayer, DLL injection) will be refused. See the "Hors périmètre" (out of scope) section of [SPEC.md](SPEC.md).
