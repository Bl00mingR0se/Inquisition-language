# INQDEF01 — Sectioned Binary ABI Definition Format (v1)

Compact, zero-GC, on-disk binary index giving **Inquisition Language v0.8** and **P-Roar** unified symbol/ABI lookup across **Java**, **Kotlin**, **C**, **C++**, and **Inquisition** without re-parsing headers or `.jar`/`.class` trees.

## Binary Layout (Little-Endian)

### 1. File Header (`16 bytes`, offset `0`)
| Offset | Size | Field | Value |
|---:|---:|---|---|
| `0` | `8` | `magic` | ASCII `INQDEF01` |
| `8` | `2` | `version` | `1` |
| `10` | `2` | `section_count` | `5` (Java, Kotlin, C, C++, Inquisition) |
| `12` | `4` | `flags` | `0` |

### 2. Section Directory (`24 bytes` × `section_count`, offset `16`)
| Offset | Size | Field | Description |
|---:|---:|---|---|
| `0` | `4` | `lang_id` | `1`=Java, `2`=Kotlin, `3`=C, `4`=C++, `5`=Inquisition |
| `4` | `4` | `fallback_lang` | Automatic fallback on miss (`Kotlin(2) -> Java(1)`, `C++(4) -> C(3)`, else `0`) |
| `8` | `8` | `file_offset` | Byte offset of section body |
| `16` | `4` | `record_count` | Number of sorted records in section |
| `20` | `4` | `record_size` | `32` bytes |

### 3. Record Format (`32 bytes`, strictly sorted by unsigned 64-bit `hash`)
| Offset | Size | Field | Description |
|---:|---:|---|---|
| `0` | `8` | `hash` | FNV-1a 64-bit hash of canonical/mangled symbol name |
| `8` | `1` | `abi` | `1`=inq, `2`=a64_c, `3`=jni, `4`=intrinsic |
| `9` | `1` | `argc` | Parameter count |
| `10` | `1` | `kind` | `1`=func, `2`=struct/class layout, `3`=field, `4`=vtable slot |
| `11` | `1` | `reserved` | `0` |
| `12` | `4` | `target_id` | Route/intrinsic/stub ID |
| `16` | `8` | `size_or_off` | Struct byte size or field offset (when `kind` = 2/3) |
| `24` | `8` | `flags` | `0` |

## Lookup & RAM Footprint
1. Read `16 B` header + `24 B × N` section table.
2. `lseek` straight to the target `lang_id` section — other languages' bytes are never read.
3. Binary-search directly on disk using a single **`32 B` record buffer** (`O(log N)` seeks).
4. On miss, follow `fallback_lang` (`Kotlin -> Java`, `C++ -> C`) up to 4 hops.

## Starter File: `defs/core_v08.def`
- `1,544 bytes` total across 5 sections (`44` records): Java (`12`), Kotlin (`5`), C (`13`), C++ (`5`), Inquisition (`9`).
- Human-readable source table: `defs/core_v08.txt`.
