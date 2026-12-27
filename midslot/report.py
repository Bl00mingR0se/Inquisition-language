import sys
TEXT = {1300: 'fsub d0, d14, d15', 1304: 'fadd d10, d0, d23', 1308: 'fadd d0, d8, d8', 1312: 'fmul d0, d0, d11', 1316: 'fadd d11, d0, d21', 1320: 'fmov d8, d10', 1324: 'fmul d14, d8, d8', 1328: 'fmul d15, d11, d11', 1332: 'mov x0, x28', 1336: 'fmov d0, x0', 1340: 'fsub d0, d0, d20', 1344: 'fadd d10, d0, d24', 1348: 'fadd d0, d9, d9', 1352: 'fmul d0, d0, d12', 1356: 'fadd d12, d0, d21', 1360: 'fmov d9, d10', 1364: 'fmul d0, d9, d9', 1368: 'fmov x28, d0', 1372: 'fmul d20, d12, d12', 1376: 'add x25, x25, #0x1', 1380: 'cmp x25, #0xc8', 1384: 'cset x0, lt', 1388: 'cbnz x0, 0x574', 1392: 'b 0x59c', 1396: 'fadd d0, d14, d15', 1400: 'mov x1, #0x0', 1404: 'movk x1, #0x0, lsl #16', 1408: 'movk x1, #0x0, lsl #32', 1412: 'movk x1, #0x4010, lsl #48', 1416: 'fmov d1, x1', 1420: 'fcmp d0, d1', 1424: 'cset x0, ls', 1428: 'cmp x0, #0x0', 1432: 'cset x0, ne', 1436: 'cbnz x0, 0x5a4', 1440: 'b 0x5d4', 1444: 'mov x0, x28', 1448: 'fmov d0, x0', 1452: 'fadd d0, d0, d20', 1456: 'mov x1, #0x0', 1460: 'movk x1, #0x0, lsl #16', 1464: 'movk x1, #0x0, lsl #32', 1468: 'movk x1, #0x4010, lsl #48', 1472: 'fmov d1, x1', 1476: 'fcmp d0, d1', 1480: 'cset x0, ls', 1484: 'cmp x0, #0x0', 1488: 'b.ne 0x514'}
c = {n: int(v) for n, v in (l.split() for l in open(sys.argv[1]))}
pct = lambda a, b: (c[a] - c[b]) * 100.0 / c[b]
print("noise, identical files: zzzz2 %+.1f%%  copy %+.1f%%" % (pct("zzzz2", "zzzz"), pct("copy", "best")))
print("zzzz %d cycles, writes dropped %d (%+.1f%%)" % (c["zzzz"], c["best"], pct("best", "zzzz")))
print("shift = blank moved here, against zzzz. mem, x0 = write against a blank here")
print("addr  %6s %6s %6s  before" % ("shift", "mem", "x0"))
for a in sorted(TEXT):
    b = "b%x" % a
    if b not in c: continue
    m, x = "m%x" % a, "x%x" % a
    print("%x   %+6.1f %+6.1f %6s  %s" % (a, pct(b, "zzzz"), pct(m, b), "%+.1f" % pct(x, b) if x in c else "-", TEXT[a]))
for f, what in (("m", "memory write"), ("x", "x0 write")):
    d = sorted((pct(n, "b" + n[1:]), n[1:]) for n in c if n[0] == f)
    print("%s: best %+.1f%% at %s, worst %+.1f%% at %s" % (what, d[0][0], d[0][1], d[-1][0], d[-1][1]))
d = sorted((pct(n, "zzzz"), n) for n in c if n not in ("zzzz", "zzzz2", "best", "copy"))
print("fastest of all against zzzz:", ", ".join("%s %+.1f%%" % (n, v) for v, n in d[:5]))
