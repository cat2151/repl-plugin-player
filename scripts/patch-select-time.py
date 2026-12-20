"""How long selecting a patch holds the UI: every way to select one, by what the app is doing.

One process per plugin and way for each start of the app, because only the first selection of
a process can meet the startup or a plugin not used yet. Prints the longest wait of each
combination with its longest part; `--out` keeps every selection as JSON lines.
Headless and silent, as scripts/e2e.py.
"""
import argparse
import json
import os
from pathlib import Path
import random
import subprocess
import sys
import tempfile

from e2e import EXE, LOGS, ROOT, patch_selections

OPERATIONS = ["use", "change", "easy", "node", "random", "pad", "container"]
# The sounds of the Pattern list's two buttons, by plugin name.
CONTAINERS = {"Surge XT": "initSaw", "Sforzando": "drumKit"}
WHENS = ["startup", "first", "another patch", "again", "reload", "scan", "uncached", "cached"]


def catalog():
    """Every instrument plugin of the patch catalog with its patches."""
    with tempfile.TemporaryDirectory() as folder:
        script = Path(folder) / "catalog.js"
        script.write_text("repl.catalogInstruments()", encoding="utf-8")
        run = subprocess.run([str(EXE), "--lang", "en", "--script", str(script)], cwd=ROOT, check=True,
                             capture_output=True, timeout=120, creationflags=subprocess.CREATE_NO_WINDOW)
    for line in run.stdout.decode("utf-8").splitlines():
        event = json.loads(line)
        if event.get("event") == "result":
            result = event["result"]
            while not isinstance(result, list):
                result = json.loads(result) if isinstance(result, str) else result.get("result", result.get("value"))
            return result
    raise RuntimeError(f"No catalog: {run.stdout[-500:]!r}")


def measure(steps):
    """Runs the steps in one process: [(step, the app's line, the stalls beside it)]."""
    existing = set(LOGS.glob("*.jsonl"))
    environment = {**os.environ, "REPL_PATCH_SELECT": json.dumps(steps)}
    with subprocess.Popen([str(EXE), "--lang", "en", "--e2e", "patch-select-time"], cwd=ROOT, env=environment,
                          stdout=subprocess.DEVNULL, stderr=subprocess.PIPE,
                          creationflags=subprocess.CREATE_NO_WINDOW) as child:
        try:
            error = child.communicate(timeout=300)[1]
        except subprocess.TimeoutExpired:
            child.kill()
            error = b"timed out"
    log = next(path for path in LOGS.glob(f"*_{child.pid}.jsonl") if path not in existing)
    if child.returncode:
        print(f"  exit {child.returncode}: {log.name} {error[-200:]!r}", flush=True)
    events = [json.loads(line) for line in log.read_text(encoding="utf-8").splitlines()]
    frames = log.with_suffix(".frames.jsonl")
    stalls = [json.loads(line) for line in frames.read_text(encoding="utf-8").splitlines()] if frames.exists() else []
    found = []
    for step, line in patch_selections(events):
        beside = [] if line is None else [s for s in stalls if s["endMs"] > line["startMs"] and s["startMs"] < line["startMs"] + line["ms"]]
        found.append((step, line, max(beside, key=lambda s: s["ms"], default=None)))
    return found, log


def main():
    sys.stdout.reconfigure(line_buffering=True)
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--plugins", nargs="*", help="plugin names; all of the catalog by default")
    parser.add_argument("--patches", nargs=2, metavar="PATCH", help="these two instead, the first the one measured uncached")
    parser.add_argument("--operations", nargs="*", default=OPERATIONS, choices=OPERATIONS)
    parser.add_argument("--seed", type=int, default=1, help="draws the two patches of each plugin")
    parser.add_argument("--out", type=Path)
    options = parser.parse_args()
    draw = random.Random(options.seed)
    rows = []
    for group in catalog():
        patches = sorted(set(group["patches"]))
        drawn = (draw.sample(patches, 2) if len(patches) > 1 else patches * 2)
        if options.plugins and group["plugin"] not in options.plugins:
            continue
        if options.patches:
            if not set(options.patches) <= set(patches):
                parser.error(f"{group['plugin']} has no such patches")
            drawn = options.patches

        def step(operation, when, patch):
            return {"operation": operation, "when": when, "plugin": group["plugin"],
                    "pluginId": group["pluginId"], "patch": patch}

        # Made in a process of its own: it loads the plugin.
        measure([step("prepare", "now", patch) for patch in drawn])
        for operation in options.operations:
            one, two = drawn
            if operation == "container":
                if group["plugin"] not in CONTAINERS:
                    continue
                one = two = CONTAINERS[group["plugin"]]
            started = [("startup", "now", one), ("another patch", "quiet", two), ("again", "quiet", one), ("reload", "reload", two)]
            settled = [("first", "quiet", one), ("scan", "scan", two)]
            plans = [started, settled]
            if group["plugin"] == "Sforzando" and operation != "container":
                # The first patch from the disk, and again after another one.
                plans.append([("another patch", "quiet", two), ("uncached", "uncached", one), ("another patch", "quiet", two), ("cached", "quiet", one)])
            for plan in plans[-1:] if options.patches else plans:
                found, log = measure([step(operation, when, patch) for _, when, patch in plan])
                for (name, _, _), (made, line, stall) in zip(plan, found):
                    line = line or {"ms": made["ms"], "parts": {}}
                    row = {"operation": operation, "when": name, "plugin": group["plugin"], "patch": made["patch"],
                           "ms": line["ms"], "parts": line["parts"], "reading": made.get("reading"), "error": made["error"], "log": log.name,
                           "stall": stall and {"ms": round(stall["ms"]), "stack": (stall.get("stacks") or [{}])[0].get("frames", [])[:30]}}
                    rows.append(row)
                    if options.out:
                        with options.out.open("a", encoding="utf-8") as out:
                            out.write(json.dumps(row) + "\n")
        print(group["plugin"], "done", flush=True)
    for operation in options.operations:
        for when in WHENS:
            for row in sorted((r for r in rows if (r["operation"], r["when"]) == (operation, when)), key=lambda r: -r["ms"])[:3]:
                name, took = max(row["parts"].items(), key=lambda part: part[1], default=("-", 0))
                reading = row["reading"]
                print(f"{operation:10} {when:14} {row['plugin']:14} {row['ms']:6.0f} ms  {name} {took:.0f}"
                      + (f"  read ahead {reading['ms']:.0f}, UI held {reading['longest']:.0f}" if reading and reading["ms"] is not None else "")
                      + (f"  error: {row['error']}" if row["error"] else ""))


if __name__ == "__main__":
    main()
