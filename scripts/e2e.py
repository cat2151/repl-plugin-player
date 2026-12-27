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
         "close-preparing", "close-creating", "mutation-close", "scope-load", "scope-master", "scope-panes", "scope-delay", "note-flow-panes", "event-list", "step-sequencer", "step-sequencer-pane", "pattern-list", "pattern-sequencer", "pattern-flow", "song", "cat-smf-editor-source", "timeline-refresh", "track-load", "mascot-pane", "track-overview", "voicevox-voice-pane", "spectrum-panes", "lissajous-panes", "spectrogram-panes",
         "syntax-sustain", "runtime-error", "stop-run", "timeline", "timeline-view", "piano-roll-cut-paste", "note-monitor", "scope", "partial-run", "snippets", "tutorials", "demo-play", "mml-clip", "chord-clip", "script-ui", "loop", "loop-update", "loop-replaces-clips", "patch-use", "patch-timbre", "patch-rescan", "patch-catalog-reload", "patch-browse", "patch-select-time", "state-load", "track-use", "reset-first-note", "dock", "dock-script-ui", "dock-plugin-ui", "scale-snap", "arpeggiator-notes", "arpeggiator-play", "arpeggiator-gap", "arpeggiator-realtime", "arpeggiator-pane", "arpeggiator-realtime-pane", "arpeggiator-visualizers", "keys", "play-loop-retrigger", "play-loop-first-note", "buffer-render", "amen-break", "amen-break-overlap", "amen-break-flow", "amen-break-arrange", "pad-start", "pad-reroll", "pad-auto-gain", "pad-repeat", "pad-phrase", "console8", "console8-reopen"]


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
    The same goes for `PatchRoleIndex::build`, which names the catalog's types only as its
    arguments: a check's own loop has carried its name. A read has frames of the catalog's own
    functions around it.
    """
    frames = log.with_suffix(".frames.jsonl")
    if not frames.exists():
        return 0, []
    stalls = [json.loads(line) for line in frames.read_text(encoding="utf-8").splitlines()]
    bad = [{"ms": s["ms"], "samples": stack["count"], "innermost": stack["frames"][:12]}
           for s in stalls for stack in s.get("stacks", [])
           if any("patch_catalog" in f and "drop_glue" not in f and "PatchRoleIndex" not in f
                  and CATALOG_READ.search(f) for f in stack["frames"])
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


def patch_selections(events):
    """Each measured step of patch-select-time with the app's own line for it."""
    selections, line = [], None
    for event in events:
        if event["event"] == "patch_select" and event["details"]["operation"] != "player start":
            line = event["details"]
        elif event["event"] == "patch_select_step":
            selections.append((event["details"], line))
            line = None
    return selections


def passed_cell(case, title):
    """The value of the cell `title` in the newest log where `case` passed."""
    logs = [path for path in LOGS.glob("*.jsonl") if not path.name.endswith(".frames.jsonl")]
    for log in sorted(logs, key=lambda path: path.stat().st_mtime, reverse=True):
        events = [json.loads(line) for line in log.read_text(encoding="utf-8").splitlines()]
        if any(e.get("event") == "e2e_pass" and e["details"]["case"] == case for e in events):
            return next(e["details"]["value"] for e in events
                        if e["event"] == "e2e_cell" and e["details"]["title"] == title)
    raise RuntimeError(f"No log where {case} passed: run it first")


def main():
    check_catalog_read_names()
    for case in sys.argv[1:] or CASES:
        existing = set(LOGS.glob("*.jsonl"))
        with subprocess.Popen([str(EXE), "--lang", "en", "--e2e", case], cwd=ROOT,
                              stdout=subprocess.PIPE, stderr=subprocess.PIPE,
                              creationflags=subprocess.CREATE_NO_WINDOW) as child:
            try:
                # Only for a hang: `amen-break` loads the snippet's drum kit over and over, seconds each for a big one.
                stdout, stderr = child.communicate(timeout=420)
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
            if case in ("scope-master", "evolve-host", "evolve-mode", "evolve-protocol", "evolve-timbre", "live-sequence", "syntax", "missing", "close-preparing", "close-creating", "mutation-close", "timeline", "piano-roll-cut-paste", "step-sequencer", "step-sequencer-pane", "pattern-list", "pattern-sequencer", "pattern-flow", "song", "cat-smf-editor-source", "song-wav", "timeline-refresh", "track-load", "track-overview", "partial-run", "snippets", "mml-clip", "chord-clip", "script-ui", "loop", "loop-update", "loop-replaces-clips", "patch-use", "patch-rescan", "patch-catalog-reload", "patch-browse", "patch-select-time", "state-load", "track-use", "reset-first-note", "dock", "dock-script-ui", "dock-plugin-ui", "note-flow-panes", "spectrogram-panes", "arpeggiator-notes", "arpeggiator-play", "arpeggiator-gap", "arpeggiator-realtime", "arpeggiator-pane", "arpeggiator-realtime-pane", "arpeggiator-visualizers", "keys", "play-loop-retrigger", "play-loop-first-note", "buffer-render", "console8", "console8-reopen"):
                assert not note_on, f"{case}: unexpected NoteOn"
            elif case in ("tutorials", "pad-start", "pad-reroll", "pad-repeat", "pad-phrase", "pad-auto-gain", "demo-play", "easy", "easy-singing", "browser-change", "evolve"):
                pass  # Built-in snippets and lib playback may play notes however they are written. Pad cells check their own.
            elif case == "event-list":
                # Auditions go through repl.midi.note; the Rust case counts them at the
                # instrument's input (src/gui/clip_panes/event_list_regression/audition.rs).
                assert not note_on, paths[0]
            elif case == "amen-break":
                assert not note_on, paths[0]
                assert any(e["event"] == "amen_break_preview" for e in events), paths[0]
                assert any(e["event"] == "amen_break_pattern" for e in events), paths[0]
                assert any(e["event"] == "amen_break_write_back" for e in events), paths[0]
                assert any(e["event"] == "amen_break_while_making" for e in events), paths[0]
                assert any(e["event"] == "amen_break_later_measure" for e in events), paths[0]
                assert any(e["event"] == "amen_break_rerun" for e in events), paths[0]
                assert any(e["event"] == "amen_break_grid_kept" for e in events), paths[0]
                assert any(e["event"] == "amen_break_heard" for e in events), paths[0]
                assert any(e["event"] == "amen_break_dry" for e in events), paths[0]
                assert any(e["event"] == "amen_break_dry_kit" for e in events), paths[0]
                assert any(e["event"] == "amen_break_buttons" for e in events), paths[0]
                assert len([e for e in events if e["event"] == "amen_break_kit_rows"]) == 3, paths[0]
                assert any(e["event"] == "amen_break_picked_twice" for e in events), paths[0]
                assert any(e["event"] == "amen_break_whole" for e in events), paths[0]
                browsed = [e["details"]["key"] for e in events if e["event"] == "amen_break_browse"]
                assert browsed == ["kit", "effect"], paths[0]
            elif case == "amen-break-overlap":
                assert not note_on, paths[0]
                assert len([e for e in events if e["event"] == "amen_break_overlap"]) == 6, paths[0]
            elif case == "amen-break-flow":
                assert not note_on, paths[0]
                assert any(e["event"] == "amen_break_flow" for e in events), paths[0]
            elif case == "amen-break-arrange":
                assert not note_on, paths[0]
                assert any(e["event"] == "amen_break_arrange" for e in events), paths[0]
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
                assert len(note_on) == 36, paths[0]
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
            if case == "pattern-sequencer":
                assert any(e["event"] == "pattern_sequencer_verified" for e in events), paths[0]
            if case == "pattern-flow":
                assert any(e["event"] == "pattern_flow_verified" for e in events), paths[0]
            if case == "song":
                assert any(e["event"] == "song_verified" for e in events), paths[0]
            if case == "cat-smf-editor-source":
                assert any(e["event"] == "cat_smf_editor_source_verified" for e in events), paths[0]
            if case == "timeline-refresh":
                assert any(e["event"] == "timeline_refresh_verified" for e in events), paths[0]
            if case == "track-overview":
                assert any(e["event"] == "track_overview_verified" for e in events), paths[0]
            if case == "track-load":
                assert any(e["event"] == "track_load_verified" for e in events), paths[0]
            if case == "arpeggiator-pane":
                assert any(e["event"] == "arpeggiator_pane_verified" for e in events), paths[0]
            if case == "arpeggiator-realtime-pane":
                assert any(e["event"] == "arpeggiator_realtime_pane_verified" for e in events), paths[0]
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
            if case == "console8-reopen":
                saved = passed_cell("console8", "save the song")
                reopened = next(e["details"]["value"] for e in events if e["event"] == "e2e_cell"
                                and e["details"]["title"] == "the saved song reopened")
                if reopened != saved:
                    raise RuntimeError(f"{case}: reopened {json.dumps(reopened)}, saved {json.dumps(saved)}")
            if case == "patch-select-time":
                selections = patch_selections(events)
                for step, line in selections:
                    assert line and line["plugin"] and line["patch"], (step, line)
                    # The parts are rounded; a pad is clicked up to a poll before its line begins.
                    assert abs(sum(line["parts"].values()) - line["ms"]) <= 5, line
                    assert step["operation"] == "pad" or abs(step["ms"] - line["ms"]) <= 60, (step, line)
                assert len(selections) == 10, paths[0]
                # Selected while the plugin scan ran, and without a wait for it.
                names = [event["event"] for event in events]
                scanned = [step["ms"] for step, _ in selections if step["when"] == "scan"]
                assert len(scanned) == 1 and scanned[0] < PATCH_STALL_MS, scanned
                *_, during, after = (i for i, name in enumerate(names) if name == "patch_select_step")
                assert "catalog_refresh_started" in names[:during], names
                assert "catalog_refresh_finished" in names[during:after], names
                cells = [{step["operation"] + " " + step["when"]: line["parts"] for step, line in selections}]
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
