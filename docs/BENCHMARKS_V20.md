# v20: Zero-Buffer Bit-Width Differential & Dropping NNAPI

To avoid L1 D-cache store-to-load forwarding penalties on Cortex-A55 cores, the token packet buffer (`toks[1024]`) was replaced with **zero-buffer scalar GPR register folding** (`0 KB` stack array). Because hash accumulation is associative and commutative mod $2^{64}$, `h = (k * 131) ^ ln ^ tg` folds directly into 4 independent registers (`c0..c3`) while preserving bit-exact **`rc=48`**.

## Bit-Width Differential (CPUs 1–5, Off `{6, 7}`, Bell-Curve CAS `4 → 8 → 2 → 1`)
*Note: Tested at 9% battery (throttled; `Solo L2` ~174–181 ms vs. ~112 ms cool baseline).*

| Variant | Standalone (`~/.rss_p`) | Solo L1 (`rc=48`) | L1 4-ch | L2 4-ch | `QUAD ALL 4` | Overlap |
| :--- | :---: | :---: | :---: | :---: | :---: | :---: |
| **`munch_8b`** | `111 ms`, **`3,064 KB`** | **`107.7 ms`** | `136.8 ms` | `288.7 ms` | `319.4 ms` | `1.90×` (47%) |
| **`munch_16b`** | `134 ms`, `3,120 KB` | `113.3 ms` | **`131.7 ms`** | `277.3 ms` | `317.6 ms` | **`1.96×` (49%)** |
| **`munch_42b`** | **`108 ms`**, `3,164 KB` | `110.8 ms` | `135.0 ms` | **`244.1 ms`** | **`314.9 ms`** | **`1.96×` (49%)** |

*Unthrottled cool reference (`v17 munch_16b`, 56% battery): `95.4 ms` Solo L1, `112.1 ms` Solo L2, **`296.4 ms` `QUAD ALL 4`**, `1.77×` overlap, `3,128 KB` RSS.*

## Dropping NNAPI (`dual_race.py`: Pure CPU + NEON)
Removing the `L3` (Neuron/APU) and `L4` (GPU) NNAPI shims removed the ~300 ms wall-time ceiling and the ~53–54 MB `Parent NN RSS` footprint.

* **Solo L1 lex (`munch_16b`):** `118.0 ms` (`rc=48`)
* **Solo L2 (`mandel_f32x4_2t x12`):** `149.1 ms` (`rc=129`)
* **Sequential:** `267.2 ms`
* **`DUAL (L1+L2)`:** **`189.3 ms`** (`L1=114.1 ms rc=48` | `L2=187.0 ms rc=129`)
* **Overlap:** **`1.41×`** (saved **`77.9 ms` / 29%**)
