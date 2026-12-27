# Inquisition Language Specification (v0.1.0 Draft)

## File Extension
- Source files use `.inq`.

## Indentation — Rule of Three (Tri-force)
- Every block level uses **3 spaces** (multiples of 3: 0, 3, 6, 9...).
- Tabs are not allowed.
- Jumping more than one level at a time (e.g. `0 -> 6`) is an error.

## Statements & Blocks
- Statements end at the newline (no `;` semicolons).
- Comments start with `#` and run to the end of the line.
- Block headers (`fun`, `if`, `else`) end with `:` followed by a 3-space indented block.
- Double `::` is rejected.

## Expressions & Delimiters
- Strings use matching `"..."` or `'...'` quotes (unclosed strings halt immediately).
- `( )`, `[ ]`, and `{ }` must be properly nested and closed.
- Values inside `( )`, `[ ]`, and `{ }` are separated by `,` commas (missing or double commas halt immediately).
- Comparisons use `==`; single `=` inside an `if` header is rejected.
- Operators, loosest first: `or`; `and`; `not`; the comparisons; `|`; `^`; `&`; `<<` `>>`; `+` `-`; `*` `/` `%`; then unary `-`, `+` and `~`.
- `-x` negates (the same as `0 - x` for integers, and flips the sign of a float), `+x` is `x`, and `~x` flips every bit of an integer.

## Error Philosophy
- Any error halts the compiler: the build stops at the first stage that finds one, no program is written, and the exit code is not zero.
- The checker collects every error it can find in one pass (up to 50) before halting.
- Each halt names `file:line:col` and the reason, shows the line with a `^` under the spot, and gives a hint where there is one:

```
Inquisition halt! demo.inq:4:9 — Missing ',' between values.
 4 | y = f(1 2)
   |         ^
  Hint: Add a ',' before this item.
```

## Numbers
- Integers are signed 64-bit. Floats are `f64` and `f32` (IEEE 754).
- Integers can be written in decimal, hex (`0xFF`) or binary (`0b1010`). `_` may stand between any two digits (`16_384`, `0xFF_FF`), in floats too (`1_000.5`).
- A number with a point or an exponent (`1.5`, `2e-3`) is a float. As in C, it is an `f64`; with `f` at the end (`1.5f`, `2e-3f`) it is an `f32`, rounded once from the text.
- Math on an `f32` value and a plain number is done in `f64`, as in C: `s * 0.1` is an `f64` result and `s * 0.1f` an `f32` one. Such a result is rounded to `f32` by itself where an `f32` is wanted (a variable, field, parameter or return that is already `f32`); a new variable takes `f64`.
- A comparison follows the same rule: for an `f32` `t = 0.1`, `t == 0.1f` is true and `t == 0.1` is false.
- Math on numbers alone (`7.0 / 0.3`) is done in `f64`, as in C.
- `name: f64 = value` (or `f32`, `int`) fixes a variable's type. Without it, the first assignment does.
- Parameters and results: `fun area(r: f64) -> f64:`. A parameter without a type is an integer.
- Integer literals convert to floats by themselves. Integer *variables* do not: write `f64(n)` or `f32(n)`.
- `f64` and `f32` variables do not mix: write `f64(a)` or `f32(b)`.
- `%`, `&`, `|`, `^`, `<<`, `>>`, `and`, `or`, `not` and conditions need integers.
- Comparisons follow IEEE: NaN is not equal to anything (itself included), and `-0.0 == 0.0`.
- `int(x)` truncates toward zero, saturates at the integer limits, and gives 0 for NaN, on every target.
- `bits(x)` is a float's bit pattern as an integer; `as_f64(n)` and `as_f32(n)` read bits as a float.
- The older `fadd`, `fsub`, `fmul`, `fdiv`, `fcmp`, `fneg` and related built-ins (ARM64 only) work on bit patterns.
- C functions (Linux and Android ARM64): `extern "libm.so" fun sqrtf(x: f32) -> f32`. Floats go in float registers (AAPCS64). `i32` and `u32` arguments and results are 32-bit. Extra variadic floats are passed as `f64`.
- Exported functions with float, `i32` or `u32` parameters can have at most 8 parameters.
- `fnaddr()` of a function with float parameters or result is not supported yet.

## Function headers
- `fun name(a, b):`, or `fun name:` with no parameters. Parameters are names separated by `,` (a trailing comma is allowed), and each name appears once.
- A parameter's type is written `name: type`, the result's `-> type`. A type is `int`, `i32`, `u32`, `f64`, `f32`, a `struct` or `iface` of the program, or a `<T>` of this function. `float` and `double` are spelled `f64` and `f32`.
- A variable declaration `name: type = value` takes `int`, `f64`, `f32` or a struct. It needs a value.
- Anything else in a header is an error: a missing comma, a value (`a = 1`), an unknown type.
- C declarations follow the same rules, with the types `int`, `i32`, `u32`, `f64` and `f32`; `...` may end the parameters of a variadic function.

## Structs

```
struct Stats:
   count
   mean: f64
   name: u8[16]

p: Stats = arena_new(sizeof(Stats))
p.count = p.count + 1
```

- `struct Name:` then one field per line: `name`, `name: type` or `name: type[n]`. Structs go at the top level or in a `mod`. Their names are program-wide: write `Stats`, not `mod.Stats`.
- Field types are `int` (the default), `i8`, `u8`, `i16`, `u16`, `i32`, `u32`, `i64`, `u64`, `f32`, `f64`, `bool`, `ptr`, or a struct declared above, stored inline. The layout is C's: each field is aligned to its size.
- A struct variable holds an address. Declare it with `p: Stats = address`, or take it as a parameter: `fun f(p: Stats):`. A variable keeps one struct type.
- `p.x` reads a field and `p.x = v` writes it, and chains work (`p.inner.x`). An integer field narrower than 8 bytes keeps the low bits of what you store, and reads back sign- or zero-extended by its type. `bool` is one byte.
- Float fields follow the number rules: integer literals convert by themselves, integer variables need `f64()` or `f32()`.
- An array field, or a struct field on its own, gives its address. Neither can be assigned as a whole. There is no indexing yet: element `i` is at `p.name + i * sizeof(u8)`.
- `sizeof(Name)`, or `sizeof` of a field type such as `sizeof(u32)`, is a size in bytes, unless the program defines its own `sizeof`.
- Like any variable, a top-level struct variable cannot be read inside a function. Pass it in.

## Atomics and threads
- `atomic_load(p)`, `atomic_store(p, v)`, `atomic_add(p, v)`, `atomic_xchg(p, v)`, `atomic_cas(p, expected, new)` and `fence()` work on every target. They act on 8 bytes at an address that is a multiple of 8, and are sequentially consistent.
- `atomic_add`, `atomic_xchg` and `atomic_cas` give the old value. `atomic_cas` stores `new` only if the old value equals `expected`. `atomic_store` and `fence` give no useful value.
- Threads (Linux x86-64 and ARM64, in programs without `extern`, `--bionic` or `--emit-so`): `h = thread_start(fnaddr(f), x)` runs `f(x)` on a new thread, and `thread_join(h)` waits for it and gives what `f` returned. `f` takes one integer.
- `thread_start` gives -1 if the thread cannot be made. `thread_join` gives -1 for -1 or 0. Join each handle once, because joining frees the thread's memory.
- Each thread has 1 MB of stack. Running past it stops the program. On ARM64, `tls_get()` starts as 0 in a new thread.
- Programs that use C libraries start threads with `pthread_create` and `pthread_join` instead.
- Windows and macOS have the atomics but no threads yet, and no `fnaddr`.

## Program end
- A `return` at the top level, or reaching the end of the file, ends the whole program, running threads included. The value is the exit code.
- A program that imports from libc ends through libc's `exit()`, so buffered `printf` output is written and `atexit` handlers run.
- A shared library (`--emit-so`) does not run top-level statements.

## Crash backtraces
- Linux and Android programs carry unwind tables (`.eh_frame` and `.eh_frame_hdr`), so a debugger or a C unwinder can walk the stack after a crash, threads included (ARM64 and x86-64).
- `--no-unwind` leaves the tables out. The file is then byte for byte what the compiler wrote before it had them.
- A debugger shows function names only for programs built with `--symtab` (linux-arm64); otherwise it shows addresses.
- Windows and macOS programs do not carry these tables yet.
- `tests/check_unwind.py` checks the tables with gdb, using the programs `tests/test_item9_crash*.inq`.

## Limits
- A program that goes past a limit does not build: the compiler prints a `FAIL` message naming it and exits with a nonzero code. It never writes a quietly broken program.
- Functions per program: 8,192. Calls to functions defined later: 32,768. String uses: 32,768.
- Variables per function: 1,024. Source file: 2 MB.
- Structs: 256. Fields in all: 4,096. Array length: 1 to 16,777,216. One struct: 1 GB.
- `tests/check_limits.py` checks these, and that large programs within them build correctly.
