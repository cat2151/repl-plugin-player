"""Real UAPMD/device/installed-Surge checks with muted playback, one process at a time."""
import json
import os
import re
from pathlib import Path
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[1]
EXE = ROOT / "target/release/repl-plugin-player.exe"
LOGS = Path(os.environ["LOCALAPPDATA"]) / "repl-plugin-player/logs"
CASES = ["evolve-host", "evolve-protocol", "evolve", "evolve-timbre", "live-sequence", "cold", "sample", "rerun", "stop", "close", "syntax", "missing",
         "close-preparing", "close-creating", "mutation-close", "scope-load", "scope-master", "scope-panes", "scope-delay", "note-flow-panes", "event-list", "step-sequencer", "step-sequencer-pane", "pattern-list", "song", "cat-smf-editor-source", "timeline-refresh", "mascot-pane", "voicevox-voice-pane", "spectrum-panes", "lissajous-panes", "spectrogram-panes",
         "syntax-sustain", "runtime-error", "stop-run", "timeline", "timeline-view", "piano-roll-cut-paste", "note-monitor", "scope", "partial-run", "snippets", "tutorials", "demo-play", "mml-clip", "chord-clip", "script-ui", "loop", "loop-update", "loop-replaces-clips", "patch-use", "patch-timbre", "patch-rescan", "patch-catalog-reload", "patch-browse", "state-load", "track-use", "reset-first-note", "dock", "dock-script-ui", "scale-snap", "arpeggiator-notes", "arpeggiator-play", "arpeggiator-pane", "arpeggiator-visualizers", "keys", "play-loop-retrigger", "play-loop-first-note"]


# Frames of the catalog's read path in src/patch_catalog.rs, matched as v0-mangled identifiers
# (length then name). Filtering the held catalog runs after `held` returns, so none of these
# is on its stack.
CATALOG_READ_NAMES = ["held", "fill", "rebuild", "read_current", "Sources", "classify"]
CATALOG_READ = re.compile(r"(?<![0-9])(?:" + "|".join(f"{len(n)}{n}" for n in CATALOG_READ_NAMES) + r")|patch_catalog_cache")


def check_catalog_read_names():
    """A renamed read-path function would make `catalog_stalls` count nothing, silently."""
    source = (ROOT / "src/patch_catalog.rs").read_text(encoding="utf-8")
    missing = [n for n in CATALOG_READ_NAMES + ["patch_catalog_cache"]
               if not re.search(rf"\b(?:fn|struct|use [\w:]*::)\s*{n}\b", source)]
    if missing:
        raise RuntimeError(f"scripts/e2e.py CATALOG_READ_NAMES are not in src/patch_catalog.rs: {missing}")


def catalog_stalls(log):
    """Stalls in which the control thread read the patch catalog itself.

    A sampled stack counts when it is inside the catalog's read path and does not wait on the
    lock: waiting for the startup preload to finish is not the catalog being read on the
    control thread, and filtering the held catalog costs a few ms.
    A drop glue frame names only a type it drops, and the linker folds identical drop glue,
    so the drop of another type (a thread join at exit) can carry the catalog's name.
    """
    frames = log.with_suffix(".frames.jsonl")
    if not frames.exists():
        return 0, []
    stalls = [json.loads(line) for line in frames.read_text(encoding="utf-8").splitlines()]
    bad = [{"ms": s["ms"], "samples": stack["count"], "innermost": stack["frames"][:12]}
           for s in stalls for stack in s.get("stacks", [])
           if any("patch_catalog" in f and "drop_glue" not in f and CATALOG_READ.search(f) for f in stack["frames"])
           and not any("lock_contended" in f for f in stack["frames"])]
    return len(stalls), bad


PATCH_STALL_MS = 150


def cell_stalls(log, cell):
    """Frame-monitor stalls of `log` overlapping the cell's wall-clock window, in ms."""
    frames = log.with_suffix(".frames.jsonl")
    if not frames.exists():
        return []
    stalls = [json.loads(line) for line in frames.read_text(encoding="utf-8").splitlines()]
    return [round(s["ms"]) for s in stalls
            if s["endMs"] >= cell["startMs"] and s["startMs"] <= cell["endMs"]]


def main():
    check_catalog_read_names()
    for case in sys.argv[1:] or CASES:
        existing = set(LOGS.glob("*.jsonl"))
        with subprocess.Popen([str(EXE), "--lang", "en", "--e2e", case], cwd=ROOT,
                              stdout=subprocess.PIPE, stderr=subprocess.PIPE,
                              creationflags=subprocess.CREATE_NO_WINDOW) as child:
            try:
                stdout, stderr = child.communicate(timeout=180)
            except subprocess.TimeoutExpired:
                child.kill()
                child.communicate()
                raise RuntimeError(f"{case}: process {child.pid} timed out")
            paths = [path for path in LOGS.glob(f"*_{child.pid}.jsonl") if path not in existing]
            if child.returncode or len(paths) != 1:
                raise RuntimeError(f"{case}: exit {child.returncode}, logs {paths}; "
                                   f"{stdout[-1000:]!r} {stderr[-1000:]!r}")
            events = [json.loads(line) for line in paths[0].read_text(encoding="utf-8").splitlines()]
            assert any(e["event"] == "startup" and e["details"]["silentOutput"] for e in events), paths[0]
            assert any(e["event"] == "bootstrap" and e["details"]["value"]["deviceOpened"] for e in events), paths[0]
            assert any(e["event"] == "e2e_pass" and e["details"]["case"] == case for e in events), paths[0]
            assert any(e["event"] == "cleanup" and e["details"]["result"]["ok"] for e in events), paths[0]
            calls = [e for e in events if e["event"] == "api"]
            note_on = [e for e in calls if e["details"]["call"]["api"] == "uapmd.sequencer.sendNoteOn"]
            if case in ("scope-master", "evolve-host", "evolve-mode", "evolve-protocol", "evolve-timbre", "live-sequence", "syntax", "missing", "close-preparing", "close-creating", "mutation-close", "timeline", "piano-roll-cut-paste", "step-sequencer", "step-sequencer-pane", "pattern-list", "song", "cat-smf-editor-source", "song-wav", "timeline-refresh", "partial-run", "snippets", "mml-clip", "chord-clip", "script-ui", "loop", "loop-update", "loop-replaces-clips", "patch-use", "patch-rescan", "patch-catalog-reload", "patch-browse", "state-load", "track-use", "reset-first-note", "dock", "dock-script-ui", "note-flow-panes", "spectrogram-panes", "arpeggiator-notes", "arpeggiator-play", "arpeggiator-pane", "arpeggiator-visualizers", "keys", "play-loop-retrigger", "play-loop-first-note"):
                assert not note_on, f"{case}: unexpected NoteOn"
            elif case in ("tutorials", "demo-play", "easy", "easy-singing", "browser-change", "evolve"):
                pass  # Built-in snippets and lib playback may play notes however they are written.
            elif case == "event-list":
                # Auditions go through repl.midi.note; the Rust case counts them at the
                # instrument's input (src/gui/clip_panes/event_list_regression/audition.rs).
                assert not note_on, paths[0]
            elif case == "mascot-pane":
                assert not note_on, paths[0]
                assert any(e["event"] == "mascot_playback_verified" for e in events), paths[0]
            elif case == "voicevox-voice-pane":
                assert not note_on, paths[0]
                assert any(e["event"] in ("voicevox_voice_pane_verified", "voicevox_voice_pane_skipped")
                           for e in events), paths[0]
            elif case in ("stop-run", "timeline-view"):
                assert len(note_on) == 2, paths[0]
            elif case == "scale-snap":
                assert not note_on, paths[0]
            elif case == "patch-timbre":
                assert len(note_on) == 27, paths[0]
            elif case == "note-monitor":
                assert len(note_on) == 7, paths[0]
            elif case == "scope":
                assert len(note_on) == 4, paths[0]
                assert [e["details"]["note"] for e in events if e["event"] == "scope_verified"] == [60, 72, 67, 64, 60], paths[0]
            elif case == "scope-panes":
                assert len(note_on) == 4, paths[0]
                assert any(e["event"] == "scope_panes_verified" for e in events), paths[0]
                assert any(e["event"] == "scope_panes_restart_verified" for e in events), paths[0]
            elif case == "spectrum-panes":
                assert len(note_on) == 2, paths[0]
                assert any(e["event"] == "spectrum_panes_verified" for e in events), paths[0]
            elif case == "lissajous-panes":
                assert len(note_on) == 2, paths[0]
                assert any(e["event"] == "lissajous_panes_verified" for e in events), paths[0]
            elif case == "scope-delay":
                assert any(e["event"] == "scope_delay_verified" for e in events), paths[0]
            elif case == "scope-load":
                assert not note_on, paths[0]
                assert [e["details"]["note"] for e in events if e["event"] == "scope_verified"] == [67, 69], paths[0]
            else:
                assert len(note_on) == 1, paths[0]
            if case == "note-flow-panes":
                assert any(e["event"] == "note_flow_panes_verified" for e in events), paths[0]
            if case == "event-list":
                assert any(e["event"] == "event_list_verified" for e in events), paths[0]
            if case == "step-sequencer":
                assert any(e["event"] == "step_sequencer_verified" for e in events), paths[0]
            if case == "step-sequencer-pane":
                assert any(e["event"] == "step_sequencer_pane_verified" for e in events), paths[0]
            if case == "pattern-list":
                assert any(e["event"] == "pattern_list_verified" for e in events), paths[0]
            if case == "song":
                assert any(e["event"] == "song_verified" for e in events), paths[0]
            if case == "cat-smf-editor-source":
                assert any(e["event"] == "cat_smf_editor_source_verified" for e in events), paths[0]
            if case == "timeline-refresh":
                assert any(e["event"] == "timeline_refresh_verified" for e in events), paths[0]
            if case == "arpeggiator-pane":
                assert any(e["event"] == "arpeggiator_pane_verified" for e in events), paths[0]
            if case == "arpeggiator-visualizers":
                assert any(e["event"] == "arpeggiator_visualizers_verified" for e in events), paths[0]
            if case == "keys":
                assert any(e["event"] == "keys_acceptance" for e in events), paths[0]
            if case == "spectrogram-panes":
                assert any(e["event"] == "spectrogram_panes_verified" for e in events), paths[0]
            # Run/error must never inject audio calls. Explicit test scripts
            # and user Stop/exit are the only post-Ready audio mutations.
            assert not any(e["details"]["reason"].startswith(("timer:", "before Run:", "script error"))
                           for e in calls), paths[0]
            if case in ("cold", "sample", "rerun", "syntax-sustain", "runtime-error", "stop-run"):
                explicit_off = [e for e in calls
                                if e["details"]["call"]["api"] == "uapmd.sequencer.sendNoteOff"
                                and e["details"]["reason"] == "Run: whole editor"]
                assert len(explicit_off) == 1, paths[0]
                delay = explicit_off[0]["monotonic_ms"] - note_on[-1]["monotonic_ms"]
                assert delay >= 1400, (paths[0], delay)
                first_run = next(e for e in events if e["event"] == "run_input")
                implicit_disable = [e for e in calls
                                    if e["monotonic_ms"] >= first_run["monotonic_ms"]
                                    and e["details"]["call"]["api"] == "uapmd.audio.setEngineEnabled"
                                    and e["details"]["call"]["args"] == [False]
                                    and e["details"]["reason"] not in
                                    ("E2E Stop before new Run", "E2E complete", "normal exit")]
                assert not implicit_disable, paths[0]
            if case in ("mml-clip", "chord-clip"):
                generated = LOGS.parent / "generated-midi"
                found = [e["details"]["value"] for e in events if e["event"] == "e2e_cell"
                         and e["details"]["title"].startswith("generated paths")]
                assert len(found) == 1 and all(Path(p).parent == generated for p in found[0]), found
            stalls, catalog = catalog_stalls(paths[0])
            if catalog:
                raise RuntimeError(f"{case}: the control thread ran the patch catalog: {catalog}")
            cells = [e["details"]["value"] for e in events if e["event"] == "e2e_cell"]
            if case == "patch-rescan":
                for cell in cells:
                    if isinstance(cell, dict) and "startMs" in cell:
                        cell_stall = cell_stalls(paths[0], cell)
                        print(json.dumps({**cell, "stalls": cell_stall}), flush=True)
                        # Six Sines' own getState twice and stateLoad stay (about 70-100 ms);
                        # the parameter value walks cost about 3 s.
                        if cell["pluginId"] == "org.baconpaul.six-sines" and not cell["created"]:
                            assert max(cell_stall, default=0) < PATCH_STALL_MS, \
                                f"{case}: patch cell stalled the UI: {cell_stall} ms"
            summary = next((e["details"] for e in events if e["event"] == "signal_check"),
                           cells[-1] if cells else {})
            skipped = next((e["details"] for e in events if e["event"].endswith("_skipped")), None)
            verdict = f"SKIP {case}: {json.dumps(skipped)}" if skipped else f"PASS {case}: {json.dumps(summary)}"
            print(f"{verdict} | stalls {stalls} | {paths[0]}", flush=True)


if __name__ == "__main__":
    main()
