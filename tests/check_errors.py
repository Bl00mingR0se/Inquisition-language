#!/usr/bin/env python3
"""Every kind of error must halt the build, write no program, and say file:line:col with the line,
a ^ under the spot and, where there is one, a hint.

usage: check_errors.py TOOLS [--target T]
TOOLS holds inq_driver and the stages. Nothing is run: every program here fails to build."""
import os
import shutil
import subprocess
import sys
import tempfile

# the exit codes of a deliberate halt: checker 1, parser and emitters 9, numbers 13
HALTS = (1, 9, 13)

PAIR = "struct Pair:\n   x: i32\n   y: i64\n\np: Pair = 0\n"

# (label, source, line, column, part of the reason, part of the hint or None)
CASES = [
    ("jumped indent", 'if 1:\n      say("a")\n', 2, 7, "Jumped from 0 to 6", "one level at a time"),
    ("indent not on the grid", 'if 1:\n    say("a")\n', 2, 5, "not a multiple of 3", "Remove 1 space"),
    ("tab indent", 'if 1:\n\tsay("a")\n', 2, 1, "Tab character", "no tabs"),
    ("missing block", 'if 1:\nsay("a")\n', 2, 1, "indented block after ':' on line 1", "3 spaces"),
    ("block missing at the end", "fun f():\n", 1, 8, "indented block", "below this line"),
    ("unexpected indent", "x = 1\n   y = 2\n", 2, 4, "Unexpected indent", "ending in ':'"),
    ("missing ':'", 'if 1\n   say("a")\n', 1, 5, "missing ':'", "Add ':'"),
    ("';'", "x = 1;\n", 1, 6, "Unexpected ';'", "newlines"),
    ("'::'", "fun f()::\n   return 0\n", 1, 9, "Double '::'", "extra ':'"),
    ("double comma", "x = f(1,,2)\n", 1, 9, "misplaced ','", "missing value"),
    ("missing comma", "x = 5\ny = f(x 2)\n", 2, 9, "Missing ','", "Add a ','"),
    ("wrong closing bracket", "x = f(1]\n", 1, 8, "'(' opened at 1:6", "Use ')'"),
    ("extra closing bracket", "x = 1)\n", 1, 6, "no matching opener", "Remove this"),
    ("unclosed bracket", "x = f(1\ny = 2\n", 1, 6, "never closed", "matching ')'"),
    ("unclosed string", 'x = 1\nsay("abc)\n', 2, 5, "Unclosed string", "closing \""),
    ("stray character", "x = 5 $ 3\n", 1, 7, "Unexpected character '$'", "typo"),
    ("another language's def", "def f():\n   return 0\n", 1, 1, "'def' is not Inquisition", "'fun'"),
    ("'&&'", "x = 1 && 2\n", 1, 7, "'&&' is not Inquisition", "'and'"),
    ("'else if'", "x = 1\nif x:\n   x = 2\nelse if x:\n   x = 3\n", 4, 1, "'elif'", None),
    ("column counts characters", 's = "héllo"\nt = "é" t2 = f("é" 1)\n', 2, 20, "Missing ','", "Add a ','"),
    ("hex without digits", "x = 0x\n", 1, 5, "no digits", "0xFF"),
    ("binary bad digit", "x = 0b102\n", 1, 5, "Bad digit", "0b takes only 0 and 1"),
    ("double underscore", "x = 1__000\n", 1, 5, "'_' may only stand", "16_384"),
    ("trailing underscore", "x = 16_\n", 1, 5, "'_' may only stand", "16_384"),
    ("too big", "x = 18446744073709551616\n", 1, 5, "over 64 bits", "18446744073709551615"),
    ("value missing", "x = 3 *\n", 1, 7, "value is needed", None),
    ("operator missing", "x = 1 2\n", 1, 7, "needs an operator", "missing here"),
    ("two operators", "x = 3 * / 2\n", 1, 9, "needs a value before it", "each side"),
    ("unset variable", "x = y + 1\n", 1, 5, "'y' is read before it has a value", "Give it a value"),
    ("unknown function", "x = 1\nfoo(x)\n", 2, 1, "'foo' is not a function", "define it with 'fun'"),
    ("wrong argument count", "fun f(a):\n   return a\nx = f(1, 2)\n", 3, 5, "takes 1 argument", "'fun' line"),
    ("'~' on a float", "x = 1.5\ny = ~x\n", 2, 5, "needs an integer", None),
    # structs
    ("unknown field", PAIR + 'p.z = 1\n', 6, 3, "'z' is not a field", "Pair has: x, y."),
    ("field of a plain number", "q = 5\nq.x = 1\n", 2, 1, "not a struct pointer", "p: Stats = addr"),
    ("assign a whole struct", "struct In:\n   a\n\nstruct Out:\n   in: In\n\no: Out = 0\no.in = 1\n", 8, 3, "whole struct or array", None),
    ("unknown field type", "struct A:\n   x: int32\n", 2, 7, "'int32' is not a field type", "A field is int"),
    ("struct defined twice", "struct A:\n   x\n\nstruct A:\n   y\n", 4, 8, "defined twice", None),
    ("field name twice", "struct A:\n   x\n   x: u8\n", 3, 4, "field twice", None),
    ("struct named like a type", "struct u8:\n   x\n", 1, 8, "built-in type", None),
    ("unknown struct", "p: Nope = 0\n", 1, 4, "a variable can be", None),
    ("calling a field", PAIR + 'p.x()\n', 6, 4, "a field can't be called", None),
    ("sizeof unknown", "x = sizeof(Nope)\n", 1, 5, "'sizeof' takes one type name", "sizeof(Stats)"),
    ("float into int field", PAIR + 'p.x = 1.5\n', 6, 7, "a float can't go where an integer is needed", None),
    ("field without ':'", "struct A:\n   x = 1\n", 2, 6, "expected ':' and a type", None),
    ("struct inside a function", "fun f():\n   struct A:\n      x\n   return 0\n", 2, 4, "belongs at the top level", None),
    ("zero-length array", "struct A:\n   x: u8[0]\n", 2, 10, "an array length", None),
    ("'.' on a number field", PAIR + 'v = p.x.y\n', 6, 8, "is not a struct", None),
    ("'.' without a name", PAIR + 'v = p. + 1\n', 6, 8, "needs a field name", None),
    ("field '=' without value", PAIR + 'p.x = \n', 6, 5, "needs a value after it", None),
    ("field with two '='", PAIR + 'p.x = 1 = 2\n', 6, 9, "'=' is unexpected", None),
    ("struct inside itself", "struct A:\n   x: A\n", 2, 7, "can't contain itself", "Use ptr"),
    ("struct without a name", "struct :\n   x\n", 1, 1, "expected a name after struct", None),
    ("two structs, one variable", "struct P:\n   x\nstruct Q:\n   y\n\na: P = 0\na: Q = 0\n", 7, 1, "already points to another struct", None),
    ("float into a struct variable", "struct P:\n   x\n\np: P = 1.5\n", 4, 1, "can't hold a float", None),
    ("'.' after a call", "fun f():\n   return 3\n\nif f().x:\n   return 1\n", 4, 7, "only works after a variable", "Store the value first"),
    ("mod.Type variable", "mod geo:\n   struct Vec:\n      x\n\nv: geo.Vec = 0\n", 5, 4, "without its mod", None),
    ("mod.Type parameter", "fun f(v: geo.Vec):\n   return 0\n", 1, 10, "without its mod", None),
    ("declaration without value", "struct P:\n   x\n\np: P\n", 4, 4, "needs a value", None),
    ("float bound of a counting loop", "i = 0\ns = 0\ncyc i < 9.5:\n   s = s + i\n   i = i + 1\n", 3, 7, "int and float are mixed", None),
    ("float total of a counting loop", "i = 0\ns = 0.5\ncyc i < 10:\n   s = s + i\n   i = i + 1\n", 4, 10, "int and float are mixed", None),
    ("top-level struct in a function", "struct A:\n   x\n\nfun f():\n   return a.x\n\na: A = 0\ny = f()\n", 5, 11, "top-level variable", None),
]


# Lines made of bytes that are not text: the message must still come out and the
# build must halt, never crash. Found by fuzzing: the search for where a character
# starts ran off the front of the source.
BROKEN = [
    ("broken bytes before a stray", b"\xb4" * 200 + b"$\n"),
    ("broken bytes, long line", b"\xb4" * 40 + b"=====" + b"\\" * 50 + b"cyc load64(1.5e308\n"),
    ("only broken bytes, then a stray", b"\x80" * 3000 + b"\n$\n"),
    ("broken bytes after the error", b"x = 1;" + b"\xbf" * 200 + b"\n"),
    ("broken bytes around the error", b"\x80" * 90 + b"x = 1;" + b"\x80" * 90),
    ("a cut character at the end", b"x = 1 $ \xc3"),
]


def broken(tools, target):
    bad = 0
    for label, src in BROKEN:
        work = tempfile.mkdtemp(prefix="errors-")
        try:
            for name in os.listdir(tools):
                if name.startswith("inq_"):
                    shutil.copy(os.path.join(tools, name), work)
            with open(os.path.join(work, "case.inq"), "wb") as f:
                f.write(src)
            r = subprocess.run(["./inq_driver", "case.inq", "out"] + target, cwd=work, capture_output=True,
                               timeout=300)
            said = (r.stdout + r.stderr).decode("utf-8", "replace")
            why = []
            if r.returncode not in HALTS:
                why.append("expected a clean halt, got rc=%d" % r.returncode)
            if os.path.exists(os.path.join(work, "out")):
                why.append("an output file was written")
            if "Build halted at the " not in said or "Inquisition halt!" not in said:
                why.append("no halt message")
            if why:
                bad += 1
                print("BAD  %-32s %s\n%s" % (label, "; ".join(why), said[-600:]))
            else:
                print("ok   %-32s halts cleanly" % label)
        finally:
            shutil.rmtree(work, ignore_errors=True)
    return bad


def main():
    args = sys.argv[1:]
    target = []
    if "--target" in args:
        i = args.index("--target")
        target = args[i:i + 2]
        del args[i:i + 2]
    tools = args[0]
    bad = 0
    for label, src, line, col, reason, hint in CASES:
        work = tempfile.mkdtemp(prefix="errors-")
        try:
            for name in os.listdir(tools):
                if name.startswith("inq_"):
                    shutil.copy(os.path.join(tools, name), work)
            with open(os.path.join(work, "case.inq"), "w", encoding="utf-8") as f:
                f.write(src)
            r = subprocess.run(["./inq_driver", "case.inq", "out"] + target, cwd=work, capture_output=True,
                               timeout=300)
            said = (r.stdout + r.stderr).decode("utf-8", "replace")
            lines = said.splitlines()
            why = []
            # a stage that crashed gets the same "Build halted" line from the
            # driver, so the exit code has to be one a stage halts with
            if r.returncode not in HALTS:
                why.append("expected a clean halt, got rc=%d" % r.returncode)
            if os.path.exists(os.path.join(work, "out")):
                why.append("an output file was written")
            if not any(t.startswith("Build halted at the ") and t.endswith("no program was written.") for t in lines):
                why.append("the driver does not say the build halted")
            head = "case.inq:%d:%d — " % (line, col)
            halts = [i for i, t in enumerate(lines) if t.startswith("Inquisition") and head in t]
            if not halts:
                why.append("no halt at " + head.strip(" —"))
            else:
                i = halts[0]
                if reason not in lines[i]:
                    why.append("reason lacks %r" % reason)
                text = src.split("\n")[line - 1]
                gutter = " " * (len(str(line)) + 1) + " | "
                if i + 2 >= len(lines) or lines[i + 1] != " %d | %s" % (line, text):
                    why.append("the source line is not shown")
                elif lines[i + 2] != gutter + _pad(text, col) + "^":
                    why.append("the ^ is not under column %d" % col)
                if hint is not None and not any(t.startswith("  Hint: ") and hint in t for t in lines[i:i + 4]):
                    why.append("no hint with %r" % hint)
            if why:
                bad += 1
                print("BAD  %-28s %s\n%s" % (label, "; ".join(why), said))
            else:
                print("ok   %-28s %s" % (label, lines[halts[0]]))
        finally:
            shutil.rmtree(work, ignore_errors=True)
    bad += broken(tools, target)
    print("ERRORS %s bad=%d" % ("OK" if bad == 0 else "FAIL", bad))
    return 1 if bad else 0


def _pad(text, col):
    """The spaces (and tabs) that line a ^ up under column col."""
    return "".join("\t" if ch == "\t" else " " for ch in text[:col - 1])


if __name__ == "__main__":
    sys.exit(main())
