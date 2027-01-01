# Benchmark Log: Zero-Buffer Lexer & Pure CPU/NEON Concurrency

Target: ARM64 (A55/A78), `CPUs 1–5` (off `{6, 7}`), CAS bell-curve (`4 -> 8 -> 2 -> 1`), zero-buffer GPR fold (`0 KB` stack), bit-exact `rc=48`/`129`/`0`.

## 1. Unthrottled Reference (`v17 munch_16b`, 56% Cool)
* Solo L1: `95.4 ms` (`rc=48`) | Solo L2 (`x12`): `112.1 ms` (`rc=129`)
* Solo L3 / L4: `159.5 ms` / `158.0 ms` (`rc=0`)
* `QUAD ALL 4`: **`296.4 ms`** (`1.77x`) | RSS: `3,128 KB`

## 2. 2-Minute Post-Soak (51.06 GB, `bad=0`)
| Binary | `n` | Data | Min | Med | MB/s | p95 | RSS |
| :--- | :---: | :---: | :---: | :---: | :---: | :---: | :---: |
| **`mis_02`** | 287 | 17.04 GB | 54.86 | 75.06 | 810.0 | 99.95 | 3260 KB |
| **`inq_mis`** | 286 | 16.98 GB | 63.44 | 87.39 | 695.7 | 118.67 | 3124 KB |
| **`mis_proar`** | 287 | 17.04 GB | 182.70 | 198.45 | 306.4 | 237.84 | 3264 KB |

## 3. `v20` Diff — 9% Off-Charger (Throttled)
| Variant | `~/.rss_p` | Solo L1 | L1 4-ch | L2 4-ch | QUAD | Overlap | NN RSS |
| :--- | :---: | :---: | :---: | :---: | :---: | :---: | :---: |
| `munch_8b` | 111ms, 3064K | 107.7 | 136.8 | 288.7 | 319.4 | 1.90x | 54488K |
| `munch_16b` | 134ms, 3120K | 113.3 | 131.7 | 277.3 | 317.6 | 1.96x | 54552K |
| `munch_42b` | 108ms, 3164K | 110.8 | 135.0 | 244.1 | 314.9 | 1.96x | 54540K |

## 4. `v20` Diff — 9% On-Charger (Early Heat Spike)
| Variant | `~/.rss_p` | Solo L1 | L1 4-ch | L2 4-ch | QUAD | Overlap | NN RSS |
| :--- | :---: | :---: | :---: | :---: | :---: | :---: | :---: |
| `munch_8b` | 167ms, 3140K | 129.4 | 247.2 | 388.0 | 390.6 | 1.82x | 54520K |
| `munch_16b` | 196ms, 3112K | 114.5 | 156.8 | 262.9 | 335.8 | 1.85x | 54564K |
| `munch_42b` | 127ms, 3092K | 103.7 | 130.7 | 272.1 | 315.7 | 1.98x | 54464K |

## 5. Throttle-Normalized Estimates (vs. Cool `v17 munch_16b`)
| Run | `L2_f` (CPU) | Norm. Solo L1 | Norm. L1 4-ch | `NN_f` | Est. QUAD |
| :--- | :---: | :---: | :---: | :---: | :---: |
| `8b` (9% off-chg) | 1.55x | 69.3 ms | 88.0 ms | 1.03x | 310.6 ms |
| `16b` (9% off-chg) | 1.61x | 70.3 ms | 81.7 ms | 1.04x | 305.7 ms |
| `42b` (9% off-chg) | 1.59x | 69.7 ms | 85.0 ms | 1.03x | 305.2 ms |
| `8b` (9% on-chg) | 2.16x | 60.0 ms | 114.6 ms | 1.07x | 366.0 ms |
| `16b` (9% on-chg) | 1.59x | 72.1 ms | 98.8 ms | 1.03x | 324.3 ms |
| `42b` (9% on-chg) | 1.69x | 61.2 ms | 77.1 ms | 1.04x | 302.3 ms |

## 6. Dropping NNAPI (`dual_race.py`: Pure CPU + NEON)
| Test | Solo L1 (`munch_16b`) | Solo L2 (`mandel_f32x4_2t`) | Seq | DUAL | Overlap |
| :--- | :---: | :---: | :---: | :---: | :---: |
| `dual_race` (L2 `1x`) | 119.3 ms (`rc=48`) | 12.7 ms (`rc=129`) | 132.0 ms | **110.0 ms** | 1.20x (17%) |
| `dual_race` (L2 `12x`) | 118.0 ms (`rc=48`) | 149.1 ms (`rc=129`) | 267.2 ms | **189.3 ms** | **1.41x** (29%) |

## 7. Key Architectural Finding
* Scalar zero-buffer `munch_16b` keeps `c0..c3`, `k`, `ln`, and `tg` in Cortex-A55 integer GPRs.
* Buffering 8/16 tokens to the stack and reloading into NEON (`v19`) added store-to-load forwarding stalls on in-order A55 cores without speeding up the variable-length `do-while` identifier loop.
