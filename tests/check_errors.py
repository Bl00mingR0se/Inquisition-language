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
]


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
            if r.returncode == 0:
                why.append("the build did not fail")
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
    print("ERRORS %s bad=%d" % ("OK" if bad == 0 else "FAIL", bad))
    return 1 if bad else 0


def _pad(text, col):
    """The spaces (and tabs) that line a ^ up under column col."""
    return "".join("\t" if ch == "\t" else " " for ch in text[:col - 1])


if __name__ == "__main__":
    sys.exit(main())
