# Test only. Moves one spare slot (the redundant movk at 0x57c) to every place
# in the two-pixel loop and fills it with a blank, a memory write or an x0 write.
# Nothing is added, so code after the loop stays put; branches are re-aimed.
import os, struct, sys
S, LO, HI = 0x57c, 0x514, 0x5d4          # slot, loop start, past the loop
TEXT, END = 0x210, 0x8c8                 # the code section
FILL = {"b": 0xd503201f, "m": 0xf81f03e0, "x": 0xf2a00000}
pad = open("pad", "rb").read()
word = lambda d, a: struct.unpack_from("<I", d, a)[0]
assert word(pad, S) == 0xf2a00001

def branch(w):
    """(shift, bits) of the offset field, or None"""
    if w & 0x7c000000 == 0x14000000: return 0, 26      # b, bl
    if w & 0xff000010 == 0x54000000: return 5, 19      # b.cond
    if w & 0x7e000000 == 0x34000000: return 5, 19      # cbz, cbnz
    if w & 0x7e000000 == 0x36000000: return 5, 14      # tbz, tbnz
    return None

for a in range(LO, HI, 4):               # nothing pc-relative may move
    w = word(pad, a)
    assert w & 0x1f000000 != 0x10000000 and w & 0x3b000000 != 0x18000000, hex(a)

def x0_free(p):
    """is x0 overwritten whole before anything can read it, from p on?"""
    a = p
    while a < HI:
        w = word(pad, a)
        if branch(w): return False
        if w & 0x9f000000 == 0x9a000000 and (w >> 5) & 31 == 31 and w & 31 == 0: return True  # cset x0
        if w & 0xffe0ffff == 0xaa0003e0: return True                                          # mov x0, xN
        rn, rd = (w >> 5) & 31, w & 31
        if rn == 0 and w >> 24 in (0x1e, 0x9e) and (w >> 16) & 7 == 7: return False           # fmov d, x0
        if w & 0xffc00000 == 0xf9000000 and rd == 0: return False                             # str x0
        if w & 0xff00001f == 0xf100001f and rn == 0: return False                             # cmp x0
        a += 4
    return False

def move(p, fill):
    """the program with the slot taken out and put back before address p"""
    old = list(range(LO, HI, 4))
    order = [a for a in old if a != S]
    at = order.index(p) if p != S else order.index(S + 4)
    order.insert(at, None)               # None = the moved slot
    new = {a: LO + 4 * i for i, a in enumerate(order) if a is not None}
    ins = LO + 4 * order.index(None)
    def target(t):
        if t == p: return ins
        if t == S: return new[S + 4] if S + 4 < HI else S + 4
        return new.get(t, t)
    out = bytearray(pad)
    struct.pack_into("<I", out, ins, FILL[fill])
    for a in range(TEXT, END, 4):
        if a == S: continue
        w, na = word(pad, a), new.get(a, a)
        f = branch(w)
        if f:
            sh, bits = f
            imm = (w >> sh) & ((1 << bits) - 1)
            if imm >> (bits - 1): imm -= 1 << bits
            imm = (target(a + 4 * imm) - na) // 4
            w = (w & ~(((1 << bits) - 1) << sh)) | ((imm & ((1 << bits) - 1)) << sh)
        struct.pack_into("<I", out, na, w)
    return bytes(out)

if __name__ == "__main__":
    os.makedirs("v", exist_ok=True)
    files = {"best": open("best", "rb").read(), "copy": open("best", "rb").read(), "zzzz": pad, "zzzz2": pad}
    for p in range(LO, HI, 4):
        if p == S + 4: continue          # same place as S
        for fill in "bmx":
            if fill == "x" and not x0_free(p): continue
            files["%s%x" % (fill, p)] = move(p, fill)
    for n, d in files.items():
        open("v/" + n, "wb").write(d); os.chmod("v/" + n, 0o755)
    open("v/list", "w").write("".join(n + "\n" for n in files))
    print(len(files), "files")
