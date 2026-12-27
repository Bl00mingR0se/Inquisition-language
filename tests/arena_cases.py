"""Behaviour programs for arena_new/free/guard/seal/exec/unseal and callp.
cases(arch) -> (name, source, exit code or "fault", stdout)."""

# "return 42" as machine code, stored as one 64-bit word
RET42 = {"arm64": "3596551104 * 4294967296 + 3531605312",            # mov x0,#42 ; ret
         "x64": str(int.from_bytes(bytes.fromhex("b82a000000c30000"), "little"))}  # mov eax,42 ; ret
RET42["mac"], RET42["win"] = RET42["arm64"], RET42["x64"]

BASIC = """fun main():
   a = arena_new(100)
   if a == 0:
      return 1
   if a % 16384 != 0:
      return 2
   store64(a, 42)
   store8(a + 16383, 7)
   if load64(a) != 42:
      return 3
   if load8(a + 16383) != 7:
      return 4
   say("new ok")
   b = arena_new(100000)
   if b == 0 or b % 16384 != 0:
      return 5
   store8(b + 114687, 5)
   if load8(b + 114687) != 5:
      return 6
   if arena_free(a, 100) != 0:
      return 7
   if arena_free(b, 100000) != 0:
      return 8
   if arena_new(0) != 0:
      return 9
   if arena_new(0 - 5) != 0:
      return 10
   if arena_new(1099511627777) != 0:
      return 11
   if arena_free(0, 10) != 0 - 1:
      return 12
   if arena_free(8, 10) != 0 - 1:
      return 13
   i = 0
   cyc i < 300:
      c = arena_new(65536)
      if c == 0:
         return 14
      store8(c + 65535, 1)
      if arena_free(c, 65536) != 0:
         return 15
      i = i + 1
   say("limits ok")
   return 42

return main()
"""

WIDTHS = """fun main():
   a = arena_new(100)
   if a == 0:
      return 1
   store64(a, 0)
   store64(a + 8, 0)
   store16(a, 65534)
   if load16(a) != 65534:
      return 2
   if loads16(a) != 0 - 2:
      return 3
   if load8(a) != 254:
      return 4
   if load8(a + 1) != 255:
      return 5
   if loads8(a) != 0 - 2:
      return 6
   if load64(a) != 65534:
      return 7
   store32(a + 8, 4294967293)
   if load32(a + 8) != 4294967293:
      return 8
   if loads32(a + 8) != 0 - 3:
      return 9
   if load64(a + 8) != 4294967293:
      return 10
   store64(a, 0 - 1)
   store16(a + 2, 4660)
   if load64(a) != 0 - 3989504001:
      return 11
   store32(a + 4, 0)
   if load64(a) != 305463295:
      return 12
   store16(a, 65541)
   store32(a + 4, 12884901897)
   if load16(a) != 5:
      return 13
   if load32(a + 4) != 9:
      return 14
   store16(a, 32767)
   store8(a + 2, 127)
   store32(a + 4, 2147483647)
   if loads16(a) != 32767:
      return 15
   if loads8(a + 2) != 127:
      return 16
   if loads32(a + 4) != 2147483647:
      return 17
   store32(a + 9, 16909060)
   if load32(a + 9) != 16909060 or load16(a + 9) != 772 or load8(a + 12) != 1:
      return 18
   if load16(a + 9) + loads16(a) * 2 + load32(a + 9) != 16975366:
      return 19
   say("widths ok")
   return 42

return main()
"""

def fault(body, size=16384):
    return ("fun main():\n   a = arena_new(%d)\n   say(\"before\")\n%s   say(\"NOT REACHED\")\n"
            "   return 0\n\nreturn main()\n" % (size, body))

GUARD = """fun main():
   a = arena_new(65536)
   if arena_guard(a + 8, 8) != 0 - 1:
      return 1
   if arena_guard(0, 16384) != 0 - 1:
      return 2
   if arena_guard(a, 0) != 0 - 1:
      return 3
   if arena_seal(a + 4096, 16384) != 0 - 1:
      return 4
   if arena_guard(a + 16384, 1) != 0:
      return 5
   store8(a + 16383, 1)
   store8(a + 32768, 1)
   say("before")
   store8(a + %d, 1)
   say("NOT REACHED")
   return 0

return main()
"""

SEAL = """fun main():
   a = arena_new(16384)
   store64(a, 9)
   if arena_seal(a, 16384) != 0:
      return 1
   if load64(a) != 9:
      return 2
   if arena_unseal(a, 16384) != 0:
      return 3
   store64(a, 10)
   if load64(a) != 10:
      return 4
   if arena_seal(a, 1) != 0:
      return 5
   say("before")
   store64(a + 8000, 11)
   say("NOT REACHED")
   return 0

return main()
"""

def execp(arch, after):
    return ("""fun main():
   a = arena_new(16384)
   store64(a, %s)
   if arena_exec(a, 16384) != 0:
      return 1
   if callp(a) != 42:
      return 2
   if arena_unseal(a, 16384) != 0:
      return 3
   store64(a + 64, 1)
   if arena_exec(a, 16384) != 0:
      return 4
   say("exec ok")
%s
return main()
""" % (RET42[arch], after))

def noexec(arch):
    return ("""fun main():
   a = arena_new(16384)
   store64(a, %s)
   say("before")
   x = callp(a)
   say("NOT REACHED")
   return 0

return main()
""" % RET42[arch])

USERFN = "fun arena_new(n):\n   return n + 1\n\nreturn arena_new(41)\n"
MACSYS = """r = syscall(197, 0, 16384, 6, 4098, 0 - 1, 0)
if r == 0 - 13:
   return 42
return 1
"""
WINSYS = """r = syscall(1, 1, 0, 0)
if r == 0 - 38:
   return 42
return 1
"""
# compile errors
ERRS = [("x = arena_new(1, 2)\n", "takes 1 argument"),
        ("x = arena_guard(1)\n", "takes 2 argument"),
        ("x = callp()\n", "needs at least one argument"),
        ("x = syscall()\n", "needs at least one argument"),
        ("fun callp(n):\n   return n\n\nreturn 0\n", "name of a built-in")]


def cases(arch):
    c = [("basic", BASIC, 42, "new ok\nlimits ok\n"),
         ("overflow write", fault("   store8(a + 16384, 1)\n"), "fault", "before\n"),
         ("underflow write", fault("   store8(a - 1, 1)\n"), "fault", "before\n"),
         ("overflow read", fault("   x = load8(a + 16384)\n"), "fault", "before\n"),
         ("far edge of guard", fault("   x = load8(a + 32767)\n"), "fault", "before\n"),
         ("use after free", fault("   r = arena_free(a, 16384)\n   x = load8(a)\n"), "fault", "before\n"),
         ("guard low edge", GUARD % 16384, "fault", "before\n"),
         ("guard rounds up", GUARD % 32767, "fault", "before\n"),
         ("seal is read only", SEAL, "fault", "before\n"),
         ("exec runs", execp(arch, "   return 42\n"), 42, "exec ok\n"),
         ("exec is not writable", execp(arch, "   store64(a, 0)\n   say(\"NOT REACHED\")\n   return 0\n"), "fault", "exec ok\n"),
         ("plain arena cannot run", noexec(arch), "fault", "before\n"),
         ("own function wins", USERFN, 42, ""),
         ("16 and 32 bit access", WIDTHS, 42, "widths ok\n")]
    if arch == "mac":
        c.append(("syscall errors are negative", MACSYS, 42, ""))
    if arch == "win":
        c.append(("syscall is refused safely", WINSYS, 42, ""))
    return c
