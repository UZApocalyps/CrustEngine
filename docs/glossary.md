# Glossary

In alphabetical order.

**Access denied** — Windows error when you are not allowed to open a process. Common fix: run the tool as administrator.

**Address** — A number that points to one byte in a process's memory. Each process has its own address space.

**Alignment** — A 4-byte value is "aligned" if its address is a multiple of 4. Scanning only aligned addresses is faster and almost always enough.

**AOB (Array Of Bytes)** — A byte pattern to search for in memory, for example `48 8B ?? ?? 89 05`. The `??` are wildcards that accept any byte.

**Architecture (32/64-bit)** — A 64-bit process uses addresses of 8 bytes, a 32-bit one uses 4 bytes.

**Debug registers (DR0–DR3)** — CPU registers that can watch up to 4 addresses and notify you when the program writes to or reads from them. They are used to answer "what writes to this address?".

**Debugger** — A program that attaches to another one to watch it run and be told about certain events.

**Freeze** — Writing a value again and again (every 100 ms by default) to stop it from changing, for example to keep health at 100.

**Handle** — A number given by Windows that stands for an open resource (here, a process). It must be closed after use; in Rust, this is done automatically by `Drop`.

**Live value** — In Rune, a value that is refreshed regularly without rebuilding the whole view.

**MockMemory** — A fake memory held in RAM, used in tests and in demo scenes so they do not depend on a real process.

**Memory region** — A contiguous block of addresses that share the same properties (protection, state, type). They are listed with `VirtualQueryEx`.

**Module** — A file loaded into a process: the `.exe` itself and its `.dll` files. Each one has a base address and a size.

**Offset** — A distance in bytes from a starting point. `game.exe+0x1234` means "0x1234 bytes after the start of the `game.exe` module".

**Page protection** — The rights of a memory area: read, write, execute (R/W/X). A `PAGE_GUARD` page triggers an alert on first access; `PAGE_NOACCESS` cannot be accessed at all. We avoid them when scanning.

**PID (Process ID)** — The unique number of a running process. It changes each time the program is launched.

**Pointer** — A value that holds the address of other data. A "pointer chain" links several levels: `base → [+off1] → [+off2] → value`.

**Process** — A running program, with its own memory.

**Rune** — The native graphical interface framework in Rust used for CrustEngine (not to be confused with the scripting language of the same name; for scripts, we use Rhai).

**Scan** — Walking through memory to find the addresses that hold a given value. **Next scans** filter the previous list (value changed, decreased…).

**Scene (Rune)** — A demo screen with fake data, which can be rendered to a PNG image without opening a window.

**Snapshot** — A copy of the memory regions at a given moment, used for the "unknown value" scan: the current state is then compared to this copy.

**Stable pointer** — A pointer chain that starts from a module (a static address): it finds the value again even after the program restarts, unlike a raw address.

**Toast** — A small notification that appears on screen (errors, confirmations).

**Virtualized (table)** — A table that only draws the visible rows, to stay smooth with millions of rows.

**WOW64** — The Windows layer that runs 32-bit programs on 64-bit Windows. Reading a 32-bit process needs a few precautions (4-byte addresses).
