#!/usr/bin/env python3
"""Measures a release build of notanib on this machine. See docs/PERFORMANCE.md.

    cargo build --release && cp target/release/notanib target/plain
    cargo build --release --features profiler
    scripts/measure.py target/plain target/release/notanib

Windows open and close while it runs. It uses its own notes and settings in a
temporary folder. Keep the windows in view: nothing is drawn in a hidden one.
"""
import os, pathlib, re, shutil, statistics, subprocess, sys, tempfile, time

plain, profiled = map(os.path.abspath, sys.argv[1:3])
root = pathlib.Path(tempfile.mkdtemp(prefix="notanib-measure-"))
notes = root / "notes"
notes.mkdir()
PARAGRAPH = (
    "## Buổi sáng\n\nA nib is a small thing: a **split sliver** of steel that turns "
    "pressure into *line*. Một buổi sáng yên tĩnh, tôi mở trang giấy trắng.\n\n"
)
SIZES = {"10 KB": 10_000, "1 MB": 1_000_000, "10 MB": 10_000_000}
for name, size in SIZES.items():
    text = PARAGRAPH * (size // len(PARAGRAPH.encode()) + 1)
    (notes / f"{name}.md").write_text(text)


def launch(binary, note, home, **env):
    env = {**os.environ, "NOTANIB_HOME": str(root / home), "RUST_LOG": "info", **env}
    started = time.perf_counter()
    process = subprocess.Popen(
        [binary, str(notes / f"{note}.md")],
        env=env, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True,
    )
    return process, started


def first_frame(process, started):
    for line in process.stdout:
        if "first frame" in line:
            return (time.perf_counter() - started) * 1000
    raise SystemExit("notanib stopped before it drew anything")


def cpu_seconds(pid):
    out = subprocess.check_output(["ps", "-o", "time=", "-p", str(pid)], text=True)
    minutes, seconds = out.strip().rsplit(":", 1)
    return int(minutes) * 60 + float(seconds)


# A copy the system has never run has to be checked and mapped from scratch.
fresh = []
for index in range(3):
    copy = root / f"copy{index}"
    shutil.copy(plain, copy)
    process, started = launch(str(copy), "10 KB", "a")
    fresh.append(first_frame(process, started))
    process.terminate(); process.wait()
print("start, first run of a new copy (ms):", [round(x) for x in fresh])

for note in SIZES:
    runs = []
    for _ in range(8 if note == "10 KB" else 3):
        process, started = launch(plain, note, "a")
        runs.append(first_frame(process, started))
        process.terminate(); process.wait()
    print(f"start, again, {note} note (ms): median {statistics.median(runs):.0f}",
          [round(x) for x in runs])

process, started = launch(plain, "10 KB", "a")
first_frame(process, started)
time.sleep(14)  # Past the caret's last blink.
before = cpu_seconds(process.pid)
time.sleep(10)
used = cpu_seconds(process.pid) - before
print(f"idle CPU over 10 s: {used * 10:.2f}%")
if sys.platform == "darwin":
    out = subprocess.run(["footprint", str(process.pid)], capture_output=True, text=True).stdout
    print("idle memory:", re.search(r"Footprint: .*?B", out).group(0))
rss = int(subprocess.check_output(["ps", "-o", "rss=", "-p", str(process.pid)]))
print(f"idle resident: {rss / 1024:.0f} MB")
process.terminate(); process.wait()

for note in SIZES:
    process, _ = launch(profiled, note, "b", NOTANIB_BENCH_KEYS="200")
    out = process.communicate(timeout=60)[0]
    found = re.search(r"typing .*", out)
    print(f"{note}:", found.group(0) if found else out[-500:])
shutil.rmtree(root)
