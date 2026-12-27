#!/usr/bin/env python3
"""Check an INQDEF01 file of C layouts against the C compiler.

usage: check_layouts.py layouts.txt layouts.def [cc]
Every struct in layouts.txt must match offsetof/sizeof/_Alignof from the
system headers. Needs a JDK for jni.h (JAVA_HOME)."""
import os
import struct
import subprocess
import sys
import tempfile

# how C spells each described struct
C_NAMES = {"sockaddr_in": "struct sockaddr_in", "timespec": "struct timespec",
           "JNINativeInterface": "struct JNINativeInterface_"}
# the JDK's JNI table goes past JNI 1.6, which is where Android's stops
SIZES = {"JNINativeInterface": 233 * 8}


def fnv1a64(s):
    h = 14695981039346656037
    for b in s.encode():
        h = ((h ^ b) * 1099511628211) & (2 ** 64 - 1)
    return h


def described(path):
    out = []
    for line in open(path):
        line = line.split("#")[0].rstrip()
        if not line:
            continue
        if line[0] not in " \t":
            kind, name = line.split()[:2]
            out.append((kind, name, []))
        else:
            out[-1][2].append(line.split()[0])
    return out


def records(path):
    data = open(path, "rb").read()
    assert data[:8] == b"INQDEF01"
    for i in range(struct.unpack_from("<H", data, 10)[0]):
        lang, _, off, count, size = struct.unpack_from("<IIQII", data, 16 + 24 * i)
        if lang == 3:
            return {struct.unpack_from("<Q", data, off + size * k)[0]:
                    struct.unpack_from("<QBBBBIQQ", data, off + size * k) for k in range(count)}
    return {}


def main():
    layouts, deffile = sys.argv[1], sys.argv[2]
    cc = sys.argv[3] if len(sys.argv) > 3 else "cc"
    jdk = os.environ["JAVA_HOME"]
    structs = described(layouts)
    src = ["#include <stddef.h>", "#include <stdio.h>", "#include <time.h>",
           "#include <netinet/in.h>", "#include <jni.h>", "int main(void) {"]
    for kind, name, fields in structs:
        c = C_NAMES[name]
        src.append('printf("%s %zu %zu\\n", "' + name + '", sizeof(' + c + '), _Alignof(' + c + '));')
        for f in fields:
            src.append('printf("%s %zu %zu\\n", "' + name + "." + f + '", offsetof(' + c + ', ' + f
                       + '), sizeof(((' + c + ' *)0)->' + f + '));')
    src.append("return 0; }")
    with tempfile.TemporaryDirectory() as tmp:
        open(tmp + "/t.c", "w").write("\n".join(src) + "\n")
        subprocess.run([cc, "-I" + jdk + "/include", "-I" + jdk + "/include/linux", "-o", tmp + "/t", tmp + "/t.c"],
                       check=True)
        lines = subprocess.run([tmp + "/t"], check=True, capture_output=True, text=True).stdout.split("\n")
    have = records(deffile)
    kinds = {name: kind for kind, name, _ in structs}
    bad = checked = 0
    for line in filter(None, lines):
        name, a, b = line.split()
        a, b = int(a), int(b)
        if name in SIZES:
            a = SIZES[name]
        record = have.get(fnv1a64(kinds[name.split(".")[0]] + " " + name))
        want = (a, b, 3 if "." in name else 2)
        got = record and (record[6], record[5], record[3])
        checked += 1
        if got != want:
            bad += 1
            print("MISMATCH", name, "want offset-or-size, size-or-align, kind", want, "got", got)
    total = sum(1 + len(f) for _, _, f in structs)
    if checked != total or len(have) != total:
        bad += 1
        print("MISMATCH record count:", len(have), "in the file,", total, "described,", checked, "checked")
    print("check_layouts: %d records checked, %d mismatches" % (checked, bad))
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
