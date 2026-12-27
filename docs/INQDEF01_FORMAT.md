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
| `12` | `4` | `target_id` | Route/intrinsic/stub ID. For `kind` 2: the alignment; for `kind` 3: the field's size in bytes |
| `16` | `8` | `size_or_off` | Struct byte size (`kind` 2) or field offset (`kind` 3) |
| `24` | `8` | `flags` | `0` |

## Lookup & RAM Footprint
1. Read `16 B` header + `24 B × N` section table.
2. `lseek` straight to the target `lang_id` section — other languages' bytes are never read.
3. Binary-search directly on disk using a single **`32 B` record buffer** (`O(log N)` seeks).
4. On miss, follow `fallback_lang` (`Kotlin -> Java`, `C++ -> C`) up to 4 hops.

## Building a file: `inq_def gen`
`inq_def gen <out.def> <input> [input ...]` reads up to 12 text files and writes one INQDEF01 file.
It checks everything first and writes nothing if any line is wrong. `#` starts a comment.

**Manifest rows** (any section):

    lang|name|hash|abi|argc|kind|target_id|size_or_off

`hash` is `0x` plus the FNV-1a 64 of `name` (checked), or `-` to have it computed.

**C layouts** (C section; C++ finds them through the fallback). Fields are indented:

    struct timespec
       tv_sec i64
       tv_nsec i64

    union value
       bytes u8[16]
       number f64

A header is `struct NAME`, `struct NAME packed` or `union NAME`. A field type is `u8 i8 bool u16 i16
u32 i32 f32 u64 i64 f64 ptr`, or an earlier struct or union; `type[count]` is an array.
Offsets and sizes follow the 64-bit Linux and Android C ABI (AArch64 and x86-64 agree for these types).
Bit-fields and anonymous members are not supported.

Records are named as in C's tag syntax: `struct NAME` (`kind` 2) and `struct NAME.field` (`kind` 3),
or `union NAME...`, with `abi` 2. Look one up with, for example,
`inq_def find defs/layouts64.def 3 "struct timespec.tv_nsec"`.

Limits: 8192 records, 1024 structs and unions, names up to 200 bytes in rows, inputs under 1 MiB each.

## Committed files
- `defs/core_v08.def` (`1,544 bytes`, 44 records): Java (12), Kotlin (5), C (13), C++ (5), Inquisition (9).
  Built from `defs/core_v08.txt`.
- `defs/layouts64.def` (`7,880 bytes`, 242 records): `sockaddr_in`, `timespec` and the JNI function
  table. Built from `defs/layouts64.txt`.

CI rebuilds both, compares them byte for byte and checks the layouts against the C headers
(`tests/check_layouts.py`).
