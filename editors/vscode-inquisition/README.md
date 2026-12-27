# Inquisition Language — VS Code Extension

Official VS Code syntax highlighting, snippets, and language configuration for **Inquisition (`.inq`)**.

## Features
- `.inq` file association and `#` comment / 3-space indent configuration
- TextMate syntax highlighting for keywords, structs and fields, types (`int`, `i8` to `u64`, `f32`, `f64`, `bool`, `ptr`), builtins (memory, arenas, floats, atomics, threads, `sizeof`), functions, strings, and decimal, hex, binary and float numbers
- Snippets: `fun`, `funf` (float function), `struct`, `cyc`, `defer`, `say`, `thread`
- Errors: a build task with `"problemMatcher": "$inquisition"` turns each halt into a clickable error at its line and column

## Local Install
Copy this folder into your VS Code extensions directory and reload VS Code:
- **Linux / macOS:** `~/.vscode/extensions/inquisition-language-1.1.0`
- **Windows:** `%USERPROFILE%\.vscode\extensions\inquisition-language-1.1.0`

## Supported 64-bit Targets
- **Linux ARM64 (ELF64):** `selfhost/inq_arm64.inq` / `selfhost/inq_driver.inq`
- **Linux x86-64 (ELF64):** `selfhost/inq_x64.inq`
- **macOS Apple Silicon (Mach-O ARM64):** `selfhost/inq_mac_arm64.inq`
- **Windows x64 (PE64 `.exe`):** `selfhost/inq_win64.inq`

Licensed under Apache-2.0.
