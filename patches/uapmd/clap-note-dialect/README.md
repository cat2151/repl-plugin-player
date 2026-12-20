# CLAP input note dialect repair

UAPMD `277aa85468795267d6cf64953af587ea18c7f653` sends every note as a native CLAP Note event.
sforzando 2.1.2.4 accepts MIDI on input port 0, so an SFZ state can restore correctly while playback remains silent.
Source generation was checked on `421d850a58356ca24a50588f7e870b13533704ab`, including preservation of upstream's realtime rendering requirement alongside the note and CC delivery repair.
It was also checked on `cc78b64a68dbe2e57f99943b7df6c9f91db83ed2`, where upstream delivers CC itself as MIDI2 or MIDI. The repair replaces that too, so CC delivery stays the same across revisions.
This repair reuses cat-plugin-player's existing dialect selection implementation: collect supported port dialects before activation, prefer native CLAP notes when supported, otherwise send MIDI, once per event. CC uses MIDI-capable ports.
UAPMD gives each instance on a track its own UMP group (`SequencerTrack::findAvailableGroup`), so an instance created while another is on the track receives group 1. The group selects the note port only when the plugin has that many input note ports; otherwise the event goes to port 0, so a single-port plugin is not silenced.
Only the note event itself is replaced: the note-on's Pitch 7.9 tuning that follows it upstream is kept, and every tuning expression (note-on and per-note pitch bend) goes to the same port as its note.

`apply.py` requires each replacement anchor to match exactly once, including the original native note emission and the CC handler (the stub, or upstream's later delivery). It generates all translation units sharing the changed class header under `target/shim/generated/clap-note-dialect`.
`uapmd-host/CMakeLists.txt` includes the repair on every configure; source and generator changes trigger reconfiguration.
The UAPMD checkout stays intact. A fresh clone with matching replacement anchors uses the same generation; unchanged generated files keep their timestamps on cached builds.
The generated Parameters translation unit retains the existing parameter-metadata overlay and switches its class-header include to the same generated header as all other CLAP units.
Missing or ambiguous anchors stop generation before output is written. The error shows the source, failed condition, revision and this README path. Check whether upstream fixed the issue before updating the replacement and rerunning the regressions.
Remove this repair and its include after upstream correctly handles MIDI-only, native-only and both-capable ports without duplicate notes and delivers group 1 notes to single-port plugins, and the regression tests pass without the repair.

Validation: `test_apply.py --source <UAPMD CLAP source directory> --work-dir <new directory outside repositories>` checks generation and drift handling; CMake target `clap_note_dialect_test` checks dialect selection, velocities, CC and the group-to-port mapping. `clap_note_native_ab` compares a real plugin through a device-free direct CLAP host. `cat-smf-editor/scripts/uapmd-effects-test.py` verifies exported SFZ states and graphs in fresh repl sessions.

Upstream report: not sent; see `UPSTREAM_REPORT.md`.
