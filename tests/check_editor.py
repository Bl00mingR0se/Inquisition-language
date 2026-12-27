#!/usr/bin/env python3
"""The editor files must match the compiler: every name the compiler looks up is highlighted,
nothing is highlighted that it does not have, and the error pattern matches its halts.

usage: check_editor.py [TOOLS]
No build is needed. With TOOLS (a folder holding inq_driver and its stages) the error pattern is
also tried on a real halt."""
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
EDITOR = os.path.join(ROOT, "editors", "vscode-inquisition")
EMITTERS = ("inq_arm64", "inq_x64", "inq_win64", "inq_mac_arm64")
FRONT = ("inq_lex", "inq_parse", "inq_checker")
# names the compiler looks up that are not words to highlight (float and double get a "write f64" halt)
NOT_WORDS = {"main", "exit", "JNI_OnLoad", "JNI_OnUnload", "ANativeActivity_onCreate", "float", "double"}
# words of other languages that the checker refuses with advice
REFUSED = {"def", "while", "for", "break", "continue"}
LOOKUP = re.compile(r'(?:match_kw|tok_word)\([^"\n]*"([A-Za-z_0-9]+)"\)')


def read(*parts):
    with open(os.path.join(*parts), encoding="utf-8") as f:
        return f.read()


def body(text, fun):
    """The lines of one top-level function."""
    m = re.search(r"^fun %s\(.*?(?=^\S|\Z)" % re.escape(fun), text, re.M | re.S)
    return text[m.start():m.end()] if m else ""


def words(grammar, key, group=None):
    """The names listed in the grammar's patterns for key (the alternation that holds them)."""
    out = set()
    for p in grammar["repository"][key]["patterns"]:
        m = re.search(r"\(([A-Za-z_0-9]+(?:\|[A-Za-z_0-9]+)+)\)", p["match"])
        if m:
            out |= set(m.group(1).split("|"))
    return out


def regexes(node):
    if isinstance(node, dict):
        for k, v in node.items():
            if k in ("match", "begin", "end"):
                yield v
            else:
                yield from regexes(v)
    elif isinstance(node, list):
        for v in node:
            yield from regexes(v)


def real_halt(tools):
    """One halt line from an actual build of a broken program."""
    work = tempfile.mkdtemp(prefix="editor-")
    try:
        for name in os.listdir(tools):
            if name.startswith("inq_"):
                shutil.copy(os.path.join(tools, name), work)
        with open(os.path.join(work, "case.inq"), "w", encoding="utf-8") as f:
            f.write("x = f(1 2)\n")
        r = subprocess.run(["./inq_driver", "case.inq", "out"], cwd=work, capture_output=True, timeout=300)
        said = (r.stdout + r.stderr).decode("utf-8", "replace")
        return next((t for t in said.splitlines() if t.startswith("Inquisition")), said)
    finally:
        shutil.rmtree(work, ignore_errors=True)


def main():
    problems = []
    grammar = json.loads(read(EDITOR, "syntaxes", "inquisition.tmLanguage.json"))
    package = json.loads(read(EDITOR, "package.json"))
    snippets = json.loads(read(EDITOR, "snippets", "inquisition.json"))
    json.loads(read(EDITOR, "language-configuration.json"))

    builtins, types, every = set(), set(), set()
    for name in EMITTERS + FRONT:
        text = read(ROOT, "selfhost", name + ".inq")
        every |= set(LOOKUP.findall(text))
        if name in EMITTERS:
            builtins |= set(LOOKUP.findall(body(text, "builtin_args")))
            builtins |= set(LOOKUP.findall(body(text, "arena_prot")))
            types |= set(LOOKUP.findall(body(text, "sx_scalar")))
            if "\nfun sx_is_sizeof(" in text:
                builtins.add("sizeof")
    if len(builtins) < 40 or len(types) < 10:
        problems.append("could not read the compiler's lists (%d built-ins, %d types)" % (len(builtins), len(types)))

    keywords = words(grammar, "keywords")
    constants = words(grammar, "constants")
    typed = words(grammar, "types")
    marked = words(grammar, "builtins")
    checks = [("built-ins the grammar misses", builtins - marked),
              ("built-ins the compiler does not have", marked - builtins),
              ("field types the grammar misses", types - typed),
              ("names the compiler looks up that the grammar does not mark",
               every - keywords - constants - typed - marked - NOT_WORDS),
              ("keywords the compiler does not have", (keywords | constants) - every),
              ("keywords the compiler refuses", keywords & REFUSED)]
    problems += ["%s: %s" % (what, ", ".join(sorted(names))) for what, names in checks if names]

    for rx in regexes(grammar):
        try:
            re.compile(rx)
        except re.error as e:
            problems.append("bad pattern %r: %s" % (rx, e))
    for label, snip in snippets.items():
        if not snip.get("prefix") or not snip.get("body"):
            problems.append("snippet %r lacks a prefix or a body" % label)

    halt = re.compile(package["contributes"]["problemPatterns"][0]["regexp"])
    samples = ["Inquisition halt! demo.inq:4:9 — Missing ',' between values.",
               "Inquisition parse halt! a b.inq:12:1 — unknown type"]
    if len(sys.argv) > 1:
        samples.append(real_halt(sys.argv[1]))
    for line in samples:
        m = halt.match(line)
        if not m or not (m.group(2).isdigit() and m.group(3).isdigit() and m.group(4)):
            problems.append("the error pattern does not read %r" % line)

    for p in problems:
        print("BAD  " + p)
    print("EDITOR %s bad=%d (%d built-ins, %d keywords, %d types)"
          % ("OK" if not problems else "FAIL", len(problems), len(marked), len(keywords), len(typed)))
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main())
