"""Run with --source <upstream CLAP dir> --work-dir <global evidence dir>."""
import argparse
import hashlib
import importlib.util
from pathlib import Path
import shutil
import sys

sys.dont_write_bytecode = True

parser = argparse.ArgumentParser()
parser.add_argument("--source", type=Path, required=True)
parser.add_argument("--work-dir", type=Path, required=True)
parser.add_argument("--metadata", type=Path)
args = parser.parse_args()
spec = importlib.util.spec_from_file_location("repair", Path(__file__).with_name("apply.py"))
repair = importlib.util.module_from_spec(spec)
spec.loader.exec_module(repair)
args.work_dir.mkdir(parents=True, exist_ok=True)
source = args.work_dir / "input"
source.mkdir()
for path in args.source.iterdir():
    if path.is_file():
        shutil.copyfile(path, source / path.name)

def snapshot(directory):
    return {p.name: hashlib.sha256(p.read_bytes()).hexdigest() for p in directory.iterdir() if p.is_file()}

before = snapshot(source)
if args.metadata:
    composed = args.work_dir / "composed"
    repair.generate(args.source, composed, args.metadata)
    parameters = (composed / args.metadata.name).read_text(encoding="utf-8")
    assert "repl_parameters::report" in parameters
    assert str((composed / "PluginFormatCLAP.hpp").resolve().as_posix()) in parameters
output = args.work_dir / "generated"
names = repair.generate(source, output)
assert len(names) == 9, names
first = snapshot(output)
times = {p.name: p.stat().st_mtime_ns for p in output.iterdir()}
assert repair.generate(source, output) == names
assert snapshot(source) == before, "input changed"
assert snapshot(output) == first, "reapply differs"
assert {p.name: p.stat().st_mtime_ns for p in output.iterdir()} == times, "reapply rewrote identical files"
for name in repair.PATCHED_FILES:
    path = source / name
    path.write_bytes(path.read_bytes().replace(b"\r\n", b"\n").replace(b"\n", b"\r\n"))
crlf = snapshot(source)
assert repair.generate(source, output) == names
assert snapshot(source) == crlf and snapshot(output) == first, "CRLF input was not reproducible/nonmutating"
header = (output / "PluginFormatCLAP.hpp").read_text(encoding="utf-8")
assert "inputNoteDialects" in header and "has_note_ports" in header and "inputNotePort" in header
realtime_requirement = "bool requiresRealTimeProcessing() const override { return requires_realtime_; }"
if realtime_requirement in (source / "PluginFormatCLAP.hpp").read_text(encoding="utf-8"):
    assert realtime_requirement in header
    instance = (output / "PluginInstanceCLAP.cpp").read_text(encoding="utf-8")
    assert "mode == AudioProcessingMode::Offline && !requiresRealTimeProcessing()" in instance
events = (output / "PluginInstanceCLAP.Events.cpp").read_text(encoding="utf-8")
assert events.count("owner->inputNotePort(group)") == 4, "note/CC/tuning must map the UMP group to a note port"
assert "evt->port_index = group;" not in events, "an event still takes the UMP group as its port"
assert "addTuningExpression(group, channel, note, offset);" in events, "the note-on's Pitch 7.9 tuning was dropped"
assert "inputNoteDialects(group)" not in events, "a group past the plugin's note ports drops the event"
for name in names:
    assert str(output.resolve().as_posix()) in (output / name).read_text(encoding="utf-8")
changed = source / "PluginInstanceCLAP.Events.cpp"
comment = "// Unrelated upstream comment\n"
changed.write_bytes(changed.read_bytes() + b"\n" + comment.encode())
assert repair.generate(source, output) == names
assert (output / changed.name).read_text(encoding="utf-8").endswith(comment)
first = snapshot(output)
reviewed = changed.read_text(encoding="utf-8")
for drift, condition in (
    (reviewed.replace("evt->header.type = CLAP_EVENT_NOTE_ON;", "evt->header.type = CLAP_EVENT_NOTE_OFF;", 1),
     "onNoteOn: expected one matching upstream event block, found 0"),
    (reviewed + "\n" + reviewed, "onNoteOn: expected one matching upstream event block, found 2"),
):
    changed.write_text(drift, encoding="utf-8")
    try:
        repair.generate(source, output)
    except RuntimeError as error:
        message = str(error)
        assert all(text in message for text in ("clap-note-dialect", str(changed.resolve()), condition, "revision", "README.md")), message
    else:
        raise AssertionError("changed replacement block was accepted")
    assert snapshot(output) == first, "failed application wrote partial output"
print("CLAP generation, unrelated changes, and fail-closed anchor validation PASS")
