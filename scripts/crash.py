#!/usr/bin/env python3
"""Kills notanib while it types, again and again, and counts what was lost.

    cargo build --release --features profiler
    scripts/crash.py target/release/notanib [runs]

Windows open and close while it runs, several at once. It uses its own notes
and settings in a temporary folder.

The app types a known text into the start of a note and says when it has. It is
stopped with SIGKILL, which it can't see coming: half the time at any moment,
and half the time as soon as a save is seen on disk. Afterwards the file has to
be exactly what was there before with the first part of the typed text in front,
and nothing older than the limit may be missing. The app is then opened again on
the same note, to see that it starts and leaves the file alone.
"""
import os, pathlib, random, shutil, signal, statistics, subprocess, sys, tempfile, threading, time
from concurrent.futures import ThreadPoolExecutor

LIMIT = 5.0  # seconds, which docs/ARCHITECTURE.md promises
SLACK = 0.25  # for the save itself, and for this script to notice a key

binary = os.path.abspath(sys.argv[1])
runs = int(sys.argv[2]) if len(sys.argv) > 2 else 100
root = pathlib.Path(tempfile.mkdtemp(prefix="notanib-crash-"))
SIZES = [0, 10_000, 1_000_000, 10_000_000]
LINE = "Một dòng đã có từ trước, và phải còn nguyên.\n"
TYPED = "nota "


def start(note, home, **env):
    env = {**os.environ, "NOTANIB_HOME": str(home), "RUST_LOG": "info", **env}
    return subprocess.Popen(
        [binary, str(note)], env=env, text=True, bufsize=1,
        stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
    )


def one(index):
    rng = random.Random(index)
    size = SIZES[index % len(SIZES)]
    during_save = index // len(SIZES) % 2 == 1
    folder = root / str(index)
    notes = folder / "notes"
    notes.mkdir(parents=True)
    note = notes / "note.md"
    before = (LINE * (size // len(LINE.encode()) + 1) if size else "").encode()
    note.write_bytes(before)

    process = start(note, folder / "home", NOTANIB_BENCH_KEYS="4000", NOTANIB_BENCH_ECHO="1")
    typed = []  # when each key was handled

    def listen():
        for line in process.stdout:
            if line.startswith("key "):
                typed.append(time.monotonic())

    threading.Thread(target=listen, daemon=True).start()
    while not typed:
        if process.poll() is not None:
            return {"index": index, "wrong": "the app stopped by itself"}
        time.sleep(0.01)
    end = time.monotonic() + rng.uniform(0.2, 13)
    while time.monotonic() < end:
        time.sleep(0.002)
    seen = False
    if during_save:
        wait = time.monotonic() + 7
        while time.monotonic() < wait and not seen:
            seen = any(name.startswith(".notanib-") for name in os.listdir(notes))
        time.sleep(rng.choice([0, 0, rng.uniform(0, 0.03)]))
    process.send_signal(signal.SIGKILL)
    killed = time.monotonic()
    process.wait()
    time.sleep(0.05)

    result = {"index": index, "size": size, "seen": seen, "typed": len(typed), "wrong": None}
    after = note.read_bytes()
    kept = len(after) - len(before)
    result["kept"] = kept
    text = (TYPED * (len(typed) // len(TYPED) + 2)).encode()
    if kept < 0 or not after.endswith(before) or after[:kept] != text[:kept]:
        result["wrong"] = "the file is damaged"
        return result
    result["lost"] = killed - typed[kept] if kept < len(typed) else 0.0
    if result["lost"] > LIMIT + SLACK:
        result["wrong"] = f"lost {result['lost']:.2f} s"
    result["left"] = len([n for n in os.listdir(notes) if n != "note.md"])

    again = start(note, folder / "home")
    if not any("first frame" in line for line in again.stdout):
        result["wrong"] = "the app didn't start again"
    time.sleep(0.3)
    again.kill()
    again.wait()
    if note.read_bytes() != after:
        result["wrong"] = "opening the note again changed it"
    result["left after opening"] = len([n for n in os.listdir(notes) if n != "note.md"])
    shutil.rmtree(folder)
    return result


with ThreadPoolExecutor(4) as pool:
    results = list(pool.map(one, range(runs)))
wrong = [r for r in results if r["wrong"]]
good = [r for r in results if not r["wrong"]]
lost = [r["lost"] for r in good]
print(f"{runs} kills, {sum(r.get('seen', False) for r in results)} of them during a save")
if lost:
    print(f"typing lost, in seconds: median {statistics.median(lost):.2f}, most {max(lost):.2f}")
    print("files left behind by a save:", sum(r["left"] for r in good),
          "| after opening again:", sum(r["left after opening"] for r in good))
for r in wrong:
    print("WRONG", r)
if not wrong:
    shutil.rmtree(root)
sys.exit(bool(wrong))
