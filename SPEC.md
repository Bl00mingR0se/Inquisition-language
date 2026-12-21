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
- Block headers (`def`, `if`, `else`) end with `:` followed by a 3-space indented block.
- Double `::` is rejected.

## Expressions & Delimiters
- Strings use matching `"..."` or `'...'` quotes (unclosed strings halt immediately).
- `( )`, `[ ]`, and `{ }` must be properly nested and closed.
- Values inside `( )`, `[ ]`, and `{ }` are separated by `,` commas (missing or double commas halt immediately).
- Comparisons use `==`; single `=` inside an `if` header is rejected.

## Error Philosophy
- All check errors are collected in a single pass.
- Every error prints `file:line:col`, a plain-English reason, and a concrete hint, then exits with status code `1` to halt builds early.
