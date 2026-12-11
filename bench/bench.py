#!/usr/bin/env python3
"""Times lado against icdiff on generated files (median of 5 runs).

usage: python3 bench/bench.py [path/to/lado]
Set ICDIFF to the icdiff command (default: "icdiff").
"""
import os
import random
import shlex
import subprocess
import sys
import tempfile
import time

lado = os.path.abspath(sys.argv[1] if len(sys.argv) > 1 else "target/release/lado")
icdiff = shlex.split(os.environ.get("ICDIFF", "icdiff"))
rng = random.Random(1)


def line(i):
    return f"value_{i} = compute({rng.randint(0, 10**6)}, {rng.randint(0, 10**6)})\n"


def small():
    a = [line(i) for i in range(20)]
    b = list(a)
    b[7] = b[7].replace("compute", "compute_fast")
    return a, b


def big():
    a = [line(i) for i in range(100_000)]
    b = list(a)
    for i in range(500, 100_000, 1000):
        b[i] = b[i].replace("compute", "compute_fast")
    return a, b


def block():
    return [line(i) for i in range(800)], [line(i) for i in range(800)]


def median_ms(cmd, env):
    times = []
    for _ in range(5):
        start = time.perf_counter()
        code = subprocess.run(cmd, stdout=subprocess.DEVNULL, env=env).returncode
        times.append((time.perf_counter() - start) * 1000)
        if code > 1:
            sys.exit(f"{cmd[0]} failed with exit code {code}")
    return sorted(times)[2]


env = dict(os.environ, CLICOLOR_FORCE="1", COLORTERM="truecolor", COLUMNS="160")
with tempfile.TemporaryDirectory() as tmp:
    for name, make in [("20 lines", small), ("100k lines, 100 edits", big), ("800-line block rewritten", block)]:
        paths = [os.path.join(tmp, side) for side in ("a", "b")]
        for path, lines in zip(paths, make()):
            with open(path, "w") as f:
                f.writelines(lines)
        ours = median_ms([lado, *paths], env)
        theirs = median_ms([*icdiff, "--cols=160", "-U", "3", *paths], env)
        print(f"{name:28} lado {ours:8.1f} ms   icdiff {theirs:8.1f} ms")
