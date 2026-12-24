<p align="center">
  <img src="assets/Inquisition.jpg" width="220" alt="Inquisition Language" />
</p>

<h1 align="center">Inquisition Language</h1>

<p align="center">
  <strong>Zero-GC, Zero-libc, Native 64-bit Systems Language &amp; Stage-0 Compiler</strong><br />
  Small, deterministic, self-hosted &bull; Powering <a href="https://github.com/Bl00mingR0se/P-Roar">Phoenix Roar (P-Roar)</a>
</p>

<p align="center">
  <img src="https://img.shields.io/badge/license-Apache--2.0-d97706?style=flat-square" alt="License: Apache-2.0" />
  <img src="https://img.shields.io/badge/release-v1.0.2-f59e0b?style=flat-square" alt="Release v1.0.2" />
  <img src="https://img.shields.io/badge/targets-arm64%20%7C%20x86__64-0ea5e9?style=flat-square" alt="Targets: arm64 | x86_64" />
  <img src="https://img.shields.io/badge/CI-5%2F5%20workflows%20green-22c55e?style=flat-square" alt="CI 5/5 green" />
</p>

---

## Core Design Principles

- **Zero-GC, Zero-libc** — Direct arena/syscall control with tiny memory overhead and predictable runtime behavior.
- **Native 64-bit ELF64 Output** — Emits standalone static-pie `x86_64` and native `arm64` binaries with no heavyweight runtime dependency.
- **Deterministic Compilation** — Built for reproducible, bit-for-bit identical output (verified with SHA-256 across repeated builds).
- **Stage-0 Foundation** — Serves as the Stage-0 compiler language for [`Bl00mingR0se/P-Roar`](https://github.com/Bl00mingR0se/P-Roar), targeting low-RAM on-demand OS/kernel builds.
- **SHA-256 Repository Format** — Commit `27eec90` (`v1.0.2`) with all 5 CI workflows green.

---

## Verified Release Footprints (`v1.0.2`)

| Binary | Size |
| :--- | :--- |
| **Linux `arm64` (Termux)** | `1,155,016 B` |
| **Linux `x86_64` (static-pie)** | `1,151,704 B` |

---

## Quick Start

Compile an Inquisition source file directly to a native 64-bit ARM64 ELF64 binary:

```bash
inquisition --emit-arm64 program.inq program-arm64
chmod +x program-arm64
./program-arm64
```

Grab the latest release binary from the [v1.0.2 release page](https://github.com/Bl00mingR0se/Inquisition-language/releases/tag/v1.0.2).

---

## Ecosystem

- **[`Inquisition-language`](https://github.com/Bl00mingR0se/Inquisition-language)** — Stage-0 compiler language (`src/`, `selfhost/`).
- **[`P-Roar`](https://github.com/Bl00mingR0se/P-Roar)** — Strictly 64-bit modular C/C++ compiler toolchain built in Inquisition (`Microdroid → Pure AOSP GSI → LineageOS / GrapheneOS`).

---

## License

Licensed under the [Apache License 2.0](LICENSE).
