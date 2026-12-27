#!/usr/bin/env python3
"""Every compiler limit must hold a big program or stop the build loudly. Never a quiet, broken one.

usage: check_limits.py TOOLS [--target T] [--runner CMD]

TOOLS holds inq_driver and its stages. Each program is built with `inq_driver t.inq out`
(plus --target T). Programs within the limits must build, and print ok when they can run here
(--runner runs them, e.g. qemu-aarch64; cross targets are not run). Programs past a limit must
stop with a nonzero exit code and a FAIL message."""
import os
import shutil
import subprocess
import sys
import tempfile


def forward_calls(n):
    return (["fun f(x):", "   s = x"] + ["   s = later(s)"] * n + ["   return s", "fun later(x):",
            "   return x + 1", "r = f(0)", "if r == %d:" % n, '   say("ok")', "return 0"])


def local_variables(n):
    body = ["v%d = %d" % (i, i) for i in range(n)] + ["s = 0"] + ["s = s + v%d" % i for i in range(n)]
    return (["fun f(x):"] + ["   " + b for b in body] + ["   return s", "r = f(0)",
            "if r == %d:" % (n * (n - 1) // 2), '   say("ok")', "return 0"])


def functions(n):
    src = []
    for i in range(n):
        src += ["fun g%d(x):" % i, "   return x + %d" % i]
    return (src + ["s = 0"] + ["s = g%d(s)" % i for i in range(n)]
            + ["if s == %d:" % (n * (n - 1) // 2), '   say("ok")', "return 0"])


def long_program(n):
    return ["s = 0"] + ["s = s + 1"] * n + ["if s == %d:" % n, '   say("ok")', "return 0"]


def structs(n):
    src = []
    for i in range(n):
        src += ["struct S%d:" % i, "   a"]
    return src + ["p: S%d = arena_new(64)" % (n - 1), "p.a = 7", "if p.a == 7:", '   say("ok")', "return 0"]


def struct_fields(n):
    return (["struct Wide:"] + ["   f%d" % i for i in range(n)] + ["p: Wide = arena_new(65536)",
            "p.f%d = 5" % (n - 1), "if p.f%d == 5:" % (n - 1), '   say("ok")', "return 0"])


TOKEN_CAP = 262144  # inq_parse and the emitters halt past this


def tiny_functions(n):
    src = []
    for i in range(n):
        src += ["fun t%d():" % i, "   return 1"]
    return src + ["if t0() + t%d() == 2:" % (n - 1), '   say("ok")', "return 0"]


def dense_forward_calls(lines):
    return (["fun f(x):", "   s = 0"] + ["   s = s + one() + one() + one() + one()"] * lines + ["   return s",
            "fun one():", "   return 1", "r = f(0)", "if r == %d:" % (4 * lines), '   say("ok")', "return 0"])


def printed_strings(n, text):
    """n strings in a branch that is never taken, so the program still prints just ok"""
    return ["x = 0", "if x == 1:"] + ['   say("%s")' % text] * n + ['say("ok")', "return 0"]


def token_program(tokens):
    """a program of exactly this many tokens, with calls and a string, that prints ok when every line ran"""
    head = ["fun step(x):", "   if x < 0:", '      say("never")', "   return x + 1", "s = 0"]
    head_tokens, tail_tokens = 30, 18   # measured with inq_lex; "if s == N:" to the end of the file
    left = tokens - head_tokens - tail_tokens
    pair = 7 + 6                        # "s = step(s)" and "s = s + 1", one added each
    pairs = left // pair - 2
    body = ["s = step(s)", "s = s + 1"] * pairs
    left -= pairs * pair
    # fill the last few tokens with lines that change nothing
    for sevens in range(left // 7 + 1):
        fours = [f for f in range(left // 4 + 1) if (left - 7 * sevens - 4 * f) >= 0 and (left - 7 * sevens - 4 * f) % 6 == 0]
        if fours:
            body += ["s = s + -0"] * sevens + ["s = s"] * fours[0] + ["s = s + 0"] * ((left - 7 * sevens - 4 * fours[0]) // 6)
            break
    return head + body + ["if s == %d:" % (2 * pairs), '   say("ok")', "return 0"]


WITHIN = [("256 structs", structs(256)), ("4,096 struct fields", struct_fields(4096)),
          ("90 functions", functions(90)), ("2,100 functions", functions(2100)),
          ("70 local variables", local_variables(70)), ("300 local variables", local_variables(300)),
          ("1,100 forward calls", forward_calls(1100)), ("8,300 forward calls", forward_calls(8300)),
          ("6,000 statements (36,000 tokens, over 64 KB of code)", long_program(6000)),
          ("80,000 tokens, past where the v1.3.7 emitter goes wrong", token_program(80000)),
          ("exactly 262,144 tokens", token_program(TOKEN_CAP)),
          ("8,300 functions", functions(8300)), ("23,000 functions", tiny_functions(23000)),
          ("33,000 forward calls", forward_calls(33000)), ("40,000 forward calls", dense_forward_calls(10000)),
          ("50,000 printed strings", printed_strings(50000, "a"))]
PAST = [("262,145 tokens", token_program(TOKEN_CAP + 1)), ("257 structs", structs(257)), ("4,097 struct fields", struct_fields(4097)),
        ("1,100 local variables", local_variables(1100)),
        ("over 1 MiB of string text", printed_strings(11000, "x" * 100)),
        ("a source over 2 MB", ["# padding " + "x" * 100] * 21000 + ['say("ok")'])]


def main():
    args = sys.argv[1:]
    target, runner = None, []
    if "--target" in args:
        i = args.index("--target")
        target = args[i + 1]
        del args[i:i + 2]
    if "--runner" in args:
        i = args.index("--runner")
        runner = args[i + 1].split()
        del args[i:i + 2]
    tools = args[0]
    bad = 0
    for label, src, past in [(a, b, False) for a, b in WITHIN] + [(a, b, True) for a, b in PAST]:
        work = tempfile.mkdtemp(prefix="limits-")
        try:
            for name in os.listdir(tools):
                if name.startswith("inq_"):
                    shutil.copy(os.path.join(tools, name), work)
            with open(os.path.join(work, "t.inq"), "w") as f:
                f.write("\n".join(src) + "\n")
            cmd = ["./inq_driver", "t.inq", "out"] + (["--target", target] if target else [])
            r = subprocess.run(cmd, cwd=work, capture_output=True, text=True, timeout=900)
            said = [line for line in (r.stdout + r.stderr).splitlines() if "FAIL" in line]
            if past:
                ok = r.returncode != 0 and bool(said)
                why = "stopped: %s" % said[0] if ok else "exit %d, %s" % (r.returncode, said[:1])
            elif r.returncode != 0:
                ok, why = False, "did not build (exit %d, %s)" % (r.returncode, said[:2])
            elif target is None:
                p = subprocess.run(runner + [os.path.join(work, "out")], capture_output=True, text=True, timeout=120)
                ok = p.returncode == 0 and p.stdout == "ok\n"
                why = "runs correctly" if ok else "WRONG: exit %d, printed %r" % (p.returncode, p.stdout[-40:])
            else:
                ok, why = True, "builds"
            print("%s %s %s: %s" % ("ok  " if ok else "BAD ", "past limit" if past else "within    ", label, why), flush=True)
            bad += not ok
        finally:
            shutil.rmtree(work)
    print("LIMITS %s bad=%d" % ("OK" if not bad else "FAILED", bad))
    sys.exit(1 if bad else 0)


if __name__ == "__main__":
    main()
