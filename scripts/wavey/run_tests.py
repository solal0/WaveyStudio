"""Run the whole workspace's tests with every core busy.

`cargo test` runs one test binary after another, so a long suite (wavey_sim
conformance, wavey_viewer fidelity) leaves most cores idle. This builds every
test binary once, then runs them side by side, longest first, plus the
doc-tests in parallel. Same pass/fail as `cargo test --workspace`.

Each binary already runs its tests on every core, so `--jobs` defaults to
half the cores. All 12 at once on a 15 GB machine ran out of memory, and
the contention failed timing goldens (wavey_sim FrameOverrun, the waveylua load
test, the offline_assets sound warning) that pass on their own.

GPU goldens (`ALONE`) run after the rest, one at a time: sharing the GPU
with the pool left `fidelity` waiting on it for an hour at 0% CPU, while on
its own it passes in about 19 minutes. Any binary still running after
`TIMEOUT` seconds is stopped and counted as failed, so a hang can't hold the
run.

usage: python scripts/wavey/run_tests.py [--jobs N] [--log-dir DIR] [-- extra cargo args]
"""

import json
import os
import re
import subprocess
import sys
import time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
# Measured in docs/wavey/BASELINE.md; started first so they don't finish last.
SLOW = ["conformance", "loren_specs", "replay", "luau", "session"]
# `rbxlua` holds the load test, which measures the server at 60 Hz: on a
# machine busy with the pool it reports a breaking point that isn't there.
ALONE = ["fidelity", "rbxlua"]
TIMEOUT = 45 * 60
RESULT = re.compile(r"test result: (\w+)\. (\d+) passed; (\d+) failed; (\d+) ignored")


def build(extra):
    cmd = ["cargo", "test", "--workspace", "--no-run", "--message-format=json", *extra]
    proc = subprocess.run(cmd, cwd=ROOT, stdout=subprocess.PIPE, text=True, encoding="utf-8")
    tests = []
    for line in proc.stdout.splitlines():
        try:
            msg = json.loads(line)
        except json.JSONDecodeError:
            continue
        if msg.get("reason") == "compiler-artifact" and msg.get("executable") and msg["profile"]["test"]:
            tests.append((msg["target"]["name"], msg["package_id"], msg["manifest_path"], msg["executable"]))
    if proc.returncode != 0:
        sys.exit(f"build failed (exit {proc.returncode}); run `cargo test --workspace --no-run` to see why")
    return tests


def rank(test):
    name = test[0]
    return SLOW.index(name) if name in SLOW else len(SLOW)


def run(test, log_dir):
    name, package, manifest, exe = test
    crate = Path(manifest).parent
    env = dict(os.environ, CARGO_MANIFEST_DIR=str(crate), CARGO_PKG_NAME=crate.name)
    started = time.monotonic()
    try:
        proc = subprocess.run([exe], cwd=crate, env=env, stdout=subprocess.PIPE,
                              stderr=subprocess.STDOUT, text=True, encoding="utf-8",
                              errors="replace", timeout=TIMEOUT)
        code, out = proc.returncode, proc.stdout
    except subprocess.TimeoutExpired as stopped:
        partial = stopped.stdout or b""
        out = partial.decode("utf-8", "replace") if isinstance(partial, bytes) else partial
        out += f"\nstopped after {TIMEOUT}s (run_tests.py TIMEOUT)\n"
        code = -1
    elapsed = time.monotonic() - started
    label = f"{crate.name}::{name}"
    (log_dir / f"{crate.name}.{name}.{Path(exe).stem}.log").write_text(out, encoding="utf-8")
    return label, code, elapsed, out


def doctests(extra, log_dir):
    started = time.monotonic()
    proc = subprocess.run(["cargo", "test", "--workspace", "--doc", *extra], cwd=ROOT,
                          stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True,
                          encoding="utf-8", errors="replace")
    (log_dir / "doctests.log").write_text(proc.stdout, encoding="utf-8")
    return "doc-tests", proc.returncode, time.monotonic() - started, proc.stdout


def main():
    args = sys.argv[1:]
    log_dir = ROOT / "target" / "wavey-test-logs"
    jobs = max(1, (os.cpu_count() or 2) // 2)
    while args[:1] in (["--log-dir"], ["--jobs"]):
        if args[0] == "--jobs":
            jobs = int(args[1])
        else:
            log_dir = Path(args[1])
        args = args[2:]
    extra = args[1:] if args[:1] == ["--"] else args
    log_dir.mkdir(parents=True, exist_ok=True)

    started = time.monotonic()
    tests = sorted(build(extra), key=rank)
    alone = [t for t in tests if t[0] in ALONE]
    tests = [t for t in tests if t[0] not in ALONE]
    built = time.monotonic() - started
    print(f"built {len(tests) + len(alone)} test binaries in {built:.0f}s; "
          f"running {jobs} at a time, then {len(alone)} alone", flush=True)

    passed = failed = ignored = 0
    broken = []
    timings = []

    def record(label, code, elapsed, out):
        nonlocal passed, failed, ignored
        timings.append((elapsed, label))
        for m in RESULT.finditer(out):
            passed += int(m[2]); failed += int(m[3]); ignored += int(m[4])
        if code != 0:
            broken.append(label)

    with ThreadPoolExecutor(max_workers=jobs) as pool:
        futures = [pool.submit(doctests, extra, log_dir)]
        futures += [pool.submit(run, t, log_dir) for t in tests]
        for future in futures:
            record(*future.result())
    for test in alone:
        record(*run(test, log_dir))

    total = time.monotonic() - started
    print(f"passed={passed} failed={failed} ignored={ignored} "
          f"binaries={len(tests) + len(alone)}+doc")
    print(f"wall={total:.0f}s (build {built:.0f}s); logs in {log_dir}")
    for elapsed, label in sorted(timings, reverse=True)[:5]:
        print(f"  {elapsed:7.1f}s {label}")
    for label in broken:
        print(f"FAILED: {label}")
    sys.exit(1 if broken else 0)


if __name__ == "__main__":
    main()
