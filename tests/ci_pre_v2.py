#!/usr/bin/env python3
"""The pre-v2 checks run by .github/workflows/pre_v2_matrix.yml.

  ci_pre_v2.py boot  x64|arm64 SEEDS OUT   rebuild the toolchain to a fixed point
  ci_pre_v2.py test  x64|arm64 TOOLS SEEDS suite, arena tests, unchanged programs
  ci_pre_v2.py cross TOOLS OUT             (Linux, either processor) emit Windows and macOS test programs
  ci_pre_v2.py run   win|mac DIR           run them on that system

SEEDS holds the v2.0.0-preview release files (inq-ARCH-*), already checked against
SHA256SUMS.txt by the workflow. Every program that is run must really start:
a missing loader or a crash never counts as a pass unless a crash is the point.
"""
import filecmp
import json
import os
import re
import shutil
import stat
import subprocess
import sys
import tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)
sys.path.insert(0, HERE)
import arena_cases  # noqa: E402

BAD = 0


def fail(what, why=""):
    global BAD
    BAD += 1
    print(f"FAIL {what}: {why}", flush=True)


def executable(path):
    os.chmod(path, os.stat(path).st_mode | stat.S_IXUSR | stat.S_IXGRP | stat.S_IXOTH)


def emitter(arch):
    return "inq_arm64" if arch == "arm64" else "inq_x64"


def modules(arch):
    """program name -> source file"""
    sfx = "" if arch == "arm64" else "_x64"
    mods = {n: n + sfx for n in ("inq_checker", "inq_lex", "inq_parse", "inq_driver")}
    mods[emitter(arch)] = emitter(arch)
    return mods


def compile_one(tools, source, out, extra=()):
    """Compile source text with the toolchain in tools. Returns (ok, messages)."""
    work = tempfile.mkdtemp(prefix="inq-")
    for name in os.listdir(tools):
        if name.startswith("inq_"):
            shutil.copy(os.path.join(tools, name), work)
            executable(os.path.join(work, name))
    with open(os.path.join(work, "in.inq"), "w", encoding="utf-8", newline="\n") as f:
        f.write(source)
    made = "out.elf"
    if tuple(extra) == ("--no-opt",):
        # an option of the ARM64 emitter, not of the driver: run the stages as the driver does
        for stage in ("inq_checker", "inq_lex", "inq_parse", "inq_arm64"):
            r = subprocess.run(["./" + stage, *(extra if stage == "inq_arm64" else ())], cwd=work,
                               capture_output=True, text=True, timeout=600)
            if r.returncode:
                break
    elif extra:
        made = "made.bin"
        cmd = ["./inq_driver", "in.inq", made, *extra]
    else:
        cmd = ["./inq_driver"]
    if tuple(extra) != ("--no-opt",):
        r = subprocess.run(cmd, cwd=work, capture_output=True, text=True, timeout=600)
    path = os.path.join(work, made)
    ok = r.returncode == 0 and os.path.isfile(path) and os.path.getsize(path) > 0
    if ok:
        shutil.copy(path, out)
        executable(out)
    shutil.rmtree(work, ignore_errors=True)
    return ok, r.stdout + r.stderr


def start(path):
    """Run a program: (exit code, or -signal) and its output."""
    d = tempfile.mkdtemp(prefix="run-")
    try:
        r = subprocess.run([os.path.abspath(path)], cwd=d, capture_output=True, timeout=60)
    except subprocess.TimeoutExpired:
        return "timeout", ""
    except OSError as e:
        return f"did not start: {e}", ""
    finally:
        shutil.rmtree(d, ignore_errors=True)
    return r.returncode, r.stdout.decode(errors="replace").replace("\r\n", "\n")


def is_fault(code):
    if not isinstance(code, int):
        return False
    return code in (-11, -10) or (code & 0xFFFFFFFF) == 0xC0000005


def check_case(name, path, want, out):
    code, text = start(path)
    good = is_fault(code) if want == "fault" else code == want
    if not good or text != out:
        fail(name, f"wanted {want} {out!r}, got {code} {text!r}")
        return False
    return True


# ---- fixed point -------------------------------------------------------------
# The most tokens the v2.0.0-preview seeds accept. (v1.3.7 wrote wrong programs
# without a word past 65,536, which is why it no longer builds this compiler.)
SEED_TOKENS = 262144


def seed_fits(seed, source, name):
    work = tempfile.mkdtemp(prefix="inq-")
    shutil.copy(source, os.path.join(work, "in.inq"))
    r = subprocess.run([os.path.join(seed, "inq_lex")], cwd=work, capture_output=True, text=True, timeout=300)
    shutil.rmtree(work)
    found = re.search(r"tokens=(\d+)", r.stdout)
    if r.returncode or not found:
        fail("seed token check " + name, f"the seed lexer did not count: {r.returncode} {r.stdout[-200:]!r}")
        return False
    if int(found.group(1)) > SEED_TOKENS:
        fail("seed token check " + name, f"{found.group(1)} tokens; the seeds stop at {SEED_TOKENS}")
        return False
    print(f"{name}: {found.group(1)} of {SEED_TOKENS} seed tokens", flush=True)
    return True


def boot(arch, seeds, out):
    out = os.path.abspath(out)
    os.makedirs(out, exist_ok=True)
    seed = os.path.join(out, "seed")
    os.makedirs(seed, exist_ok=True)
    for part in ("checker", "lex", "parse", "driver", "emit"):
        name = emitter(arch) if part == "emit" else "inq_" + part
        shutil.copy(os.path.join(seeds, f"inq-{'arm64' if arch == 'arm64' else 'x64'}-{part}"),
                    os.path.join(seed, name))
        executable(os.path.join(seed, name))
    for name, src in modules(arch).items():
        if not seed_fits(seed, os.path.join(ROOT, "selfhost", src + ".inq"), name):
            return
    previous = seed
    for stage in ("s2", "s3", "s4"):
        d = os.path.join(out, stage)
        os.makedirs(d, exist_ok=True)
        for name, src in modules(arch).items():
            with open(os.path.join(ROOT, "selfhost", src + ".inq"), encoding="utf-8") as f:
                ok, log = compile_one(previous, f.read(), os.path.join(d, name))
            if not ok:
                fail(f"{stage} {name}", log[-800:])
                return
        previous = d
    for name in modules(arch):
        same = filecmp.cmp(os.path.join(out, "s3", name), os.path.join(out, "s4", name), shallow=False)
        print(f"{arch} {name}: stage 3 == stage 4: {'yes' if same else 'NO'}")
        if not same:
            fail(name, "no fixed point")
    tools = os.path.join(out, "tools")
    shutil.copytree(os.path.join(out, "s4"), tools, dirs_exist_ok=True)


# ---- Linux tests -------------------------------------------------------------
ARM64_BUILTINS = {"test_step22_dce_fcmp.inq": "'fcmp' is not a function",
                  "test_evlc_pack.inq": "'i2f64' is not a function"}

PLAIN = {
    "loops": "fun sum(n):\n   i = 1\n   s = 0\n   cyc i <= n:\n      s = s + i\n      i = i + 1\n   return s\n\n"
             "say(\"go\")\nx = sum(100)\nif x == 5050:\n   say(\"ok\")\n   return 7\nreturn 1\n",
    "recursion": "fun fib(n):\n   if n < 2:\n      return n\n   a = fib(n - 1)\n   b = fib(n - 2)\n"
                 "   return a + b\n\nx = fib(20)\nif x == 6765:\n   say(\"fib ok\")\n   return 0\nreturn 1\n",
    "defer": "fun work():\n   defer say(\"second\")\n   defer say(\"first\")\n   say(\"body\")\n   return 3\n\n"
             "r = work()\nreturn r\n",
    "bits": "a = 6 * 7\nb = a << 4\nc = b >> 2\nif c == 168:\n   say(\"bits ok\")\n   return 0\nreturn 1\n",
}


def next_seed(arch, tools, work):
    """Seeds made from this compiler must take a compiler source past the old 65,536 limit."""
    print("== the next seed: a compiler source of over 100,000 tokens", flush=True)
    name = emitter(arch)
    with open(os.path.join(ROOT, "selfhost", name + ".inq"), encoding="utf-8") as f:
        src = f.read()
    extra = "".join(f"fun pad_next_seed_{i}(a, b):\n   if a > b:\n      return a * b + {i}\n   return a + b\n\n"
                    for i in range(1500))
    at = src.index("\nfun ") + 1
    grown = os.path.join(work, "grown")
    shutil.copytree(tools, grown)
    ok, log = compile_one(tools, src[:at] + extra + src[at:], os.path.join(grown, name))
    if not ok:
        return fail("next seed", "did not build: " + log[-300:])
    outputs = []
    for t in (tools, grown):
        exe = os.path.join(work, "by_" + os.path.basename(t))
        ok, log = compile_one(t, PLAIN["loops"], exe)
        if not ok:
            return fail("next seed", "the compiler it built does not compile: " + log[-300:])
        with open(exe, "rb") as f:
            outputs.append(f.read())
    if outputs[0] != outputs[1]:
        return fail("next seed", "the grown compiler writes different programs")
    # equal bytes could be equally broken: the program has to start and end cleanly too
    code, text = start(os.path.join(work, "by_grown"))
    if (code, text) != (7, "go\nok\n"):
        return fail("next seed", f"the program it wrote gives the wrong result: {code} {text[-200:]!r}")
    print("   built, writes the same program, and that program runs", flush=True)


def test(arch, tools, seeds_boot):
    tools = os.path.abspath(tools)
    work = tempfile.mkdtemp(prefix="pre-v2-")

    print("== error, limit and editor checks", flush=True)
    for script in ("check_errors.py", "check_limits.py", "check_editor.py"):
        r = subprocess.run([sys.executable, os.path.join(HERE, script), tools], capture_output=True, text=True,
                           timeout=1800)
        print(f"{script}: exit {r.returncode}: {(r.stdout.strip().splitlines() or ['(no output)'])[-1]}", flush=True)
        if r.returncode:
            fail(script, (r.stdout + r.stderr)[-1500:])

    print("== arena tests", flush=True)
    good = 0
    cases = arena_cases.cases(arch)
    for n, (name, src, want, out) in enumerate(cases):
        exe = os.path.join(work, f"arena{n}")
        ok, log = compile_one(tools, src, exe)
        if not ok:
            fail(name, "did not build: " + log[-400:])
        elif check_case(name, exe, want, out):
            good += 1
    print(f"arena cases passed: {good}/{len(cases)}")
    for src, needle in arena_cases.ERRS:
        ok, log = compile_one(tools, src, os.path.join(work, "err"))
        if ok or needle not in log:
            fail("arena compile error", f"{src!r}: wanted a halt with {needle!r}: {log[-300:]}")
    print(f"arena compile errors checked: {len(arena_cases.ERRS)}")

    print("== programs without arena_* behave as with the v2.0.0-preview seed", flush=True)
    seed = os.path.join(os.path.abspath(seeds_boot), "seed")
    good = 0
    for name, src in PLAIN.items():
        results = []
        for label, t in (("seed", seed), ("new", tools)):
            exe = os.path.join(work, f"{name}.{label}")
            ok, log = compile_one(t, src, exe)
            results.append(start(exe) if ok else ("did not build", log[-300:]))
        code, text = results[1]
        if results[0] != results[1] or not isinstance(code, int) or code < 0 or not text:
            fail("unchanged " + name, f"seed {results[0]} new {results[1]}")
        else:
            good += 1
    print(f"unchanged programs: {good}/{len(PLAIN)}")

    next_seed(arch, tools, work)

    print("== a v1.3.7 lexer with this parser must stop with a message", flush=True)
    mixed = os.path.join(work, "mixed")
    shutil.copytree(tools, mixed)
    old_lex = os.environ.get("OLD_LEX", "")
    if not os.path.isfile(old_lex):
        fail("mixed toolchain", "OLD_LEX must name the verified v1.3.7 lexer")
    else:
        shutil.copy(old_lex, os.path.join(mixed, "inq_lex"))
        executable(os.path.join(mixed, "inq_lex"))
    ok, log = compile_one(mixed, PLAIN["loops"], os.path.join(work, "mixed.out"))
    if ok or "no tok2.tmp" not in log:
        fail("mixed toolchain", f"built={ok}: {log[-300:]!r}")

    print("== tests/*.inq: build, run, and compare with --no-opt", flush=True)
    for name in sorted(os.listdir(HERE)):
        if not name.endswith(".inq"):
            continue
        with open(os.path.join(HERE, name), encoding="utf-8") as f:
            src = f.read()
        if "\nextern " in "\n" + src:
            print(f"   skip {name}: it calls C libraries (Android); not run here")
            continue
        if ("x64" in name and arch != "x64") or ("arm64" in name and arch != "arm64"):
            print(f"   skip {name}: written for the other processor")
            continue
        exe = os.path.join(work, name + ".bin")
        ok, log = compile_one(tools, src, exe)
        if arch == "x64" and name in ARM64_BUILTINS:
            # SPEC.md: the f* built-ins are ARM64 only. x86-64 must refuse them out loud.
            if ok or ARM64_BUILTINS[name] not in log:
                fail(name, "x86-64 should halt with " + ARM64_BUILTINS[name])
            else:
                print(f"   {name}: x86-64 halts as documented ({ARM64_BUILTINS[name]})")
            continue
        if not ok:
            fail(name, "did not build: " + log[-300:])
            continue
        code, text = start(exe)
        crashes = "crash" in name
        # a test program returns 0 when everything in it passed
        if not isinstance(code, int) or (code != 0 and not crashes):
            fail(name, f"did not run cleanly: {code} {text[-200:]!r}")
            continue
        note = ""
        if arch == "arm64":
            plain = os.path.join(work, name + ".noopt")
            ok, log = compile_one(tools, src, plain, ("--no-opt",))
            other = start(plain) if ok else ("did not build", log[-200:])
            if other != (code, text):
                fail(name, f"optimized {code} {text[-100:]!r} vs --no-opt {other}")
                continue
            note = ", same without the optimizer"
        print(f"   ran  {name}: exit {code}, {len(text)} bytes of output{note}: {text.strip()[-60:]!r}")


# ---- Windows and macOS -------------------------------------------------------
def cross(tools, out):
    tools = os.path.abspath(tools)
    os.makedirs(out, exist_ok=True)
    both = tempfile.mkdtemp(prefix="cross-")
    for name in os.listdir(tools):
        shutil.copy(os.path.join(tools, name), both)
    # each emitter runs on this host, so it is built from the source with this host's system calls
    sfx = "_x64" if "inq_x64" in os.listdir(tools) else ""
    for name in ("inq_win64", "inq_mac_arm64"):
        with open(os.path.join(ROOT, "selfhost", name + sfx + ".inq"), encoding="utf-8") as f:
            ok, log = compile_one(tools, f.read(), os.path.join(both, name))
        if not ok:
            fail("build " + name, log[-600:])
            return
    for system, target, ext in (("win", "win64", ".exe"), ("mac", "mac-arm64", ".macho")):
        d = os.path.join(out, system)
        os.makedirs(d, exist_ok=True)
        items = list(arena_cases.cases(system))
        items += [("plain " + n, s, None, None) for n, s in PLAIN.items()]
        # the Windows and macOS backends do their own float typing: run it there too
        for n in ("test_item6_float.inq", "test_float_suffix.inq"):
            with open(os.path.join(HERE, n), encoding="utf-8") as f:
                items.append((n, f.read(), None, None))
        manifest = []
        for n, (name, src, want, text) in enumerate(items):
            exe = os.path.join(d, f"p{n}{ext}")
            ok, log = compile_one(both, src, exe, ("--target", target))
            if not ok:
                fail(f"{system} {name}", "did not build: " + log[-400:])
                continue
            if want is None:
                # expected result of a plain program: what the Linux build of it does
                linux = os.path.join(both, "linux.bin")
                ok, log = compile_one(tools, src, linux)
                want, text = start(linux) if ok else (None, None)
            manifest.append([name, f"p{n}{ext}", want, text])
        with open(os.path.join(d, "manifest.json"), "w") as f:
            json.dump(manifest, f, indent=1)
        print(f"{system}: {len(manifest)}/{len(items)} programs emitted")


def run_native(system, d):
    with open(os.path.join(d, "manifest.json")) as f:
        manifest = json.load(f)
    good = 0
    for name, exe, want, text in manifest:
        path = os.path.abspath(os.path.join(d, exe))
        if system == "mac":
            executable(path)
            subprocess.run(["codesign", "--force", "--sign", "-", path], check=True, capture_output=True)
        if check_case(name, path, want, text):
            good += 1
            print(f"ok   {name}")
    print(f"{system} programs passed: {good}/{len(manifest)}")
    if not manifest:
        fail("run", "nothing to run")


if __name__ == "__main__":
    what = sys.argv[1]
    if what == "boot":
        boot(sys.argv[2], sys.argv[3], sys.argv[4])
    elif what == "test":
        test(sys.argv[2], sys.argv[3], sys.argv[4])
    elif what == "cross":
        cross(sys.argv[2], sys.argv[3])
    elif what == "run":
        run_native(sys.argv[2], sys.argv[3])
    else:
        sys.exit(__doc__)
    print(f"PRE-V2 {what.upper()} {'OK' if BAD == 0 else 'FAIL'} bad={BAD}")
    sys.exit(1 if BAD else 0)
