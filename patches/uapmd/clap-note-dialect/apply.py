"""Generate build-local CLAP sources; validate every input before writing."""
from pathlib import Path
import re
import subprocess
import sys

HERE = Path(__file__).resolve().parent
PATCHED_FILES = ("PluginFormatCLAP.hpp", "PluginInstanceCLAP.cpp", "PluginInstanceCLAP.Events.cpp")
NATIVE_NOTE = '''        auto evt = reinterpret_cast<clap_event_note_t *>(owner->events_in->tryAllocate(alignof(void *),
                                                                                       sizeof(clap_event_note_t)));
        if (!evt)
            return;
        evt->header.size = sizeof(clap_event_note_t);
        evt->header.time = timestamp();
        evt->header.space_id = CLAP_CORE_EVENT_SPACE_ID;
        evt->header.type = CLAP_EVENT_NOTE_{event};
        evt->header.flags = 0;
        evt->note_id = -1;
        evt->port_index = group;
        evt->channel = channel;
        evt->key = note;
        evt->velocity = (double) velocity / UINT16_MAX;'''

UPSTREAM_CC = ('        addMidiChannelMessage(group, channel, 0xB, index & 0x7F, data, '
               'index & 0x7F, static_cast<uint8_t>(data >> 25));\n')

def generate(source, output, metadata=None):
    source, output = Path(source).resolve(), Path(output).resolve()
    if source == output or source in output.parents:
        raise ValueError("output must be outside the dependency checkout")
    current = source
    try:
        texts = {}
        for name in PATCHED_FILES:
            current = source / name
            texts[name] = current.read_text(encoding="utf-8")
        for path in source.glob("*.cpp"):
            current = path
            text = path.read_text(encoding="utf-8")
            if '#include "PluginFormatCLAP.hpp"' in text:
                texts.setdefault(path.name, text)

        def once(name, old, new):
            nonlocal current
            current = source / name
            if texts[name].count(old) != 1:
                raise ValueError(f"{name}: expected exactly one {old!r}")
            texts[name] = texts[name].replace(old, new)

        once("PluginFormatCLAP.hpp", "        CLAPUmpInputDispatcher ump_input_dispatcher{this};",
             "        std::vector<uint32_t> input_note_dialects;\n"
             "        bool has_note_ports{false};\n"
             "        uint32_t inputNoteDialects(uint16_t port) const {\n"
             "            if (!has_note_ports) return CLAP_NOTE_DIALECT_CLAP;\n"
             "            return port < input_note_dialects.size() ? input_note_dialects[port] : 0;\n"
             "        }\n"
             "        uint16_t inputNotePort(uint16_t group) const {\n"
             "            if (!has_note_ports) return group;\n"
             "            return uh::clap_dialect::port_for_group(group, input_note_dialects.size());\n"
             "        }\n        CLAPUmpInputDispatcher ump_input_dispatcher{this};")
        once("PluginInstanceCLAP.cpp", "            activated_ = plugin->activate(configuration.sampleRate, 1, configuration.bufferSizeInSamples);",
             "            // Main thread, before activation: never query in the audio callback.\n"
             "            has_note_ports = plugin->canUseNotePorts();\n"
             "            input_note_dialects.clear();\n"
             "            if (has_note_ports) {\n"
             "                input_note_dialects.resize(plugin->notePortsCount(true), 0);\n"
             "                for (uint32_t i = 0; i < input_note_dialects.size(); ++i) {\n"
             "                    clap_note_port_info_t port{};\n"
             "                    if (plugin->notePortsGet(i, true, &port))\n"
             "                        input_note_dialects[i] = port.supported_dialects;\n"
             "                }\n            }\n"
             "            activated_ = plugin->activate(configuration.sampleRate, 1, configuration.bufferSizeInSamples);")
        name = "PluginInstanceCLAP.Events.cpp"
        current = source / name
        for method, call in [("onNoteOn", "note"), ("onNoteOff", "note"), ("onCC", "cc")]:
            head = rf"^(    void PluginInstanceCLAP::CLAPUmpInputDispatcher::{method}\([^\n]+\) \{{)\n"
            if method == "onCC":
                # An empty body, or the CC delivery of later upstream revisions.
                pattern = head + rf"(?:(?:[ \t]*(?://[^\n]*)?\n)*|{re.escape(UPSTREAM_CC)})    \}}"
                tail = "\n    }"
                args = "port, channel, index, data, timestamp()"
            else:
                # Only the native note event is replaced; what follows it (the note's tuning) is kept.
                event = "ON" if method == "onNoteOn" else "OFF"
                pattern, tail = head + re.escape(NATIVE_NOTE.format(event=event)) + r"(?=\n)", ""
                args = f"{'true' if method == 'onNoteOn' else 'false'}, port, channel, note, velocity, timestamp()"
            replacement = (rf"\1\n        const auto port = owner->inputNotePort(group);\n"
                           rf"        uh::clap_dialect::{call}([&](size_t size) -> void* {{\n"
                           "            return owner->events_in->tryAllocate(alignof(void*), size);\n"
                           "        }, owner->inputNoteDialects(port), " + args + ");" + tail)
            texts[name], count = re.subn(pattern, replacement, texts[name], flags=re.M)
            if count != 1:
                raise ValueError(f"{method}: expected one matching upstream event block, found {count}")
        # A note's tuning goes to the port its note went to.
        once(name, "        evt->port_index = group;\n        evt->channel = channel;\n"
                   "        evt->expression_id = CLAP_NOTE_EXPRESSION_TUNING;",
             "        evt->port_index = static_cast<int16_t>(owner->inputNotePort(group));\n"
             "        evt->channel = channel;\n        evt->expression_id = CLAP_NOTE_EXPRESSION_TUNING;")
        # Policy constants and the group-to-port helper are used in the class declaration.
        texts["PluginFormatCLAP.hpp"] = (f'#include "{(HERE / "note_dialect.h").as_posix()}"\n'
                                         + texts["PluginFormatCLAP.hpp"])
        for name, text in list(texts.items()):
            def include(match):
                path = match[1]
                if path == "PluginFormatCLAP.hpp":
                    return f'#include "{(output / path).as_posix()}"'
                original = source / path
                return f'#include "{original.resolve().as_posix()}"' if original.is_file() else match[0]
            texts[name] = re.sub(r'#include "([^"\n]+)"', include, text)
        if metadata is not None:
            path = Path(metadata)
            current = path
            overlay = path.read_text(encoding="utf-8")
            original_header = f'#include "{(source / "PluginFormatCLAP.hpp").as_posix()}"'
            if overlay.count(original_header) != 1 or 'repl_parameters::report' not in overlay:
                raise ValueError("parameter-metadata overlay changed; inspect composition")
            texts[path.name] = overlay.replace(original_header, f'#include "{(output / "PluginFormatCLAP.hpp").as_posix()}"')
        output.mkdir(parents=True, exist_ok=True)
        for name, text in texts.items():
            path = output / name
            if not path.exists() or path.read_text(encoding="utf-8") != text:
                path.write_text(text, encoding="utf-8", newline="\n")
        return sorted(n for n in texts if n.endswith(".cpp"))
    except (OSError, ValueError) as error:
        revision = subprocess.run(["git", "-C", str(source), "rev-parse", "HEAD"],
                                  capture_output=True, text=True).stdout.strip() or "unknown"
        raise RuntimeError(f"[clap-note-dialect] NOT applied; target: {current}; "
                           f"condition: {error}; UAPMD revision: {revision}; instructions: {HERE / 'README.md'}") from error

if __name__ == "__main__":
    try:
        print(";".join(generate(*sys.argv[1:])))
    except (RuntimeError, ValueError) as error:
        sys.exit(str(error))
