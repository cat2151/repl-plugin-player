"""Keep routed builtins in the DAG, with only the implicit track fader after it."""
import re
from pathlib import Path
import subprocess
import sys

HERE = Path(__file__).resolve().parent


def generate(source, output, node_header=None, engine_source=None):
    source, output = Path(source).resolve(), Path(output).resolve()
    if source == output or source.parent in output.parents:
        raise ValueError('output must be outside the dependency source directory')
    text = source.read_text(encoding='utf-8')

    def once(old, new):
        nonlocal text
        if text.count(old) != 1:
            raise ValueError(f'expected one occurrence: {old!r}')
        text = text.replace(old, new)

    for comment in [
        '        // Built-in nodes are processed by the dedicated post-DAG chain below.\n'
        '        // Keep the default linear topology limited to plug-in nodes so a built-in\n'
        '        // such as the implicit track gain is not compiled and processed twice.\n',
        '        // Built-in nodes are applied after the plug-in DAG in processAudio().\n'
        '        // They must not become DAG runtimes as well, or they would be processed\n'
        '        // once in topo_order and once again by the post-DAG chain.\n',
    ]:
        once(comment + '        auto& orderedNodes = state.nodes;',
             '        std::vector<std::shared_ptr<AudioGraphNode>> orderedNodes(state.nodes.begin(), state.nodes.end());\n'
             '        for (const auto& node : state.builtin_nodes)\n'
             '            if (node && node->nodeId() != "builtin:track_gain")\n'
             '                orderedNodes.push_back(node);')
    once('''        // Built-in nodes are outside the plug-in DAG and form the final serial
        // stage, matching the ordering used by AudioPluginGraph.
        if (!state.builtin_nodes.empty()) {
            if (!state.nodes.empty())
                process.advanceToNextNode();
            for (size_t i = 0; i < state.builtin_nodes.size(); ++i) {
                if (state.builtin_nodes[i])
                    state.builtin_nodes[i]->processAudio(process);
                if (i + 1 < state.builtin_nodes.size())
                    process.advanceToNextNode();
            }
        }''', '''        // The implicit track fader stays after all routed audio.
        for (const auto& node : state.builtin_nodes) {
            if (node && node->nodeId() == "builtin:track_gain") {
                process.advanceToNextNode();
                node->processAudio(process);
            }
        }''')
    header = Path(node_header).resolve() if node_header else source.parent / 'AudioPluginNodeImpl.hpp'
    if not header.is_file():
        raise ValueError('node header missing')
    once('#include "AudioPluginNodeImpl.hpp"', f'#include "{header.as_posix()}"')
    text = f'#include "{(HERE / "routing.hpp").as_posix()}"\n' + text
    once('''        bool appendEventsForGroup(remidy::EventSequence& dst, remidy::EventSequence& src, uint8_t group) {
            auto* bytes = static_cast<const uint8_t*>(src.getMessages());
            size_t offset = 0;
            while (offset + sizeof(uint32_t) <= src.position()) {
                auto* words = reinterpret_cast<const uint32_t*>(bytes + offset);
                const auto messageType = static_cast<uint8_t>(words[0] >> 28);
                const auto wordCount = umppi::umpSizeInInts(messageType);
                const auto size = static_cast<size_t>(wordCount) * sizeof(uint32_t);
                if (offset + size > src.position())
                    break;
                const auto msgGroup = static_cast<uint8_t>((words[0] >> 24) & 0x0F);
                if (group == 0xFF || msgGroup == group)
                    if (!appendEventBytes(dst, bytes + offset, size))
                        return false;
                offset += size;
            }
            return true;
        }''', '''        bool appendEventsForGroup(remidy::EventSequence& dst, remidy::EventSequence& src, uint8_t group) {
            return repl_dag::appendEventsForGroup(dst, src, group);
        }''')
    once('            if (pluginImpl && pluginNode && instance) {',
         '            if (pluginImpl && pluginNode && instance) {\n'
         '                repl_dag::normalizeInstanceGroup(runtime.process.eventIn(), group);')
    once('pluginImpl->prepareEventInput(runtime.process.eventIn(), group);',
         'pluginImpl->prepareEventInput(runtime.process.eventIn(), 0xFF);')
    outputs = {output: text.encode('utf-8')}
    if engine_source is not None:
        engine_source = Path(engine_source).resolve()
        engine = engine_source.read_text(encoding='utf-8')
        old = 'track.setProcessingGroup(instanceId, fb ? fb->group() : static_cast<uint8_t>(0xFF));'
        if engine.count(old) != 1:
            raise ValueError(f'{engine_source}: expected unique processing group assignment')
        engine = engine.replace(old, '''const auto assignment = explicit_group_assignments_.find(instanceId);
            const auto assigned = assignment == explicit_group_assignments_.end() ? static_cast<uint8_t>(0xFF) : assignment->second;
            track.setProcessingGroup(instanceId, repl_dag::processingGroup(assigned, fb ? fb->group() : static_cast<uint8_t>(0xFF)));''')
        fields = '        UapmdFunctionBlockManager function_block_manager{};'
        setter = '                    t->setInstanceGroup(instanceId, group);'
        if engine.count(fields) != 1 or engine.count(setter) != 1:
            raise ValueError(f'{engine_source}: explicit group lifecycle anchors changed')
        engine = engine.replace(fields, fields + '\n        std::unordered_map<int32_t, uint8_t> explicit_group_assignments_;')
        engine = engine.replace(setter, setter + '\n                    explicit_group_assignments_[instanceId] = group;')
        permanent_removal = (
            r'^( +)notifyPluginInstanceWillBeDestroyed\(instanceId\);\n'
            r'\1\{\n\1    std::lock_guard<std::mutex> lock\(instance_map_mutex_\);\n'
            r'\1    plugin_instances_\.erase\(instanceId\);$')
        engine, erase_count = re.subn(permanent_removal,
            r'\g<0>\n\1    explicit_group_assignments_.erase(instanceId);', engine, flags=re.M)
        if erase_count != 2:
            raise ValueError(f'{engine_source}: expected two permanent instance removals')
        if 'pending_plugin_reloads_' in engine or 'discardPluginReloadGraphs' in engine:
            discard_methods = list(re.finditer(
                r'^    void discardPluginReloadGraphs\(SequencerEngine& engine\) \{\n.*?^    \}',
                engine, re.M | re.S))
            if len(discard_methods) != 1:
                raise ValueError(f'{engine_source}: expected one discardPluginReloadGraphs definition')
            method = discard_methods[0]
            discard = ('                impl->notifyPluginInstanceWillBeDestroyed(plugin.id);\n'
                       '                track->removeInstance(plugin.id);')
            if method[0].count(discard) != 1:
                raise ValueError(f'{engine_source}: expected one removal of an unloaded instance')
            patched = method[0].replace(discard,
                discard + '\n                impl->explicit_group_assignments_.erase(plugin.id);')
            engine = engine[:method.start()] + patched + engine[method.end():]
        engine = re.sub(r'#include "([^"\n]+)"',
            lambda m: f'#include "{(engine_source.parent / m[1]).resolve().as_posix()}"'
                if (engine_source.parent / m[1]).is_file() else m[0], engine)
        engine = f'#include "{(HERE / "routing.hpp").as_posix()}"\n#include <unordered_map>\n' + engine
        outputs[output.parent / engine_source.name] = engine.encode('utf-8')
    output.parent.mkdir(parents=True, exist_ok=True)
    for path, encoded in outputs.items():
        if not path.exists() or path.read_bytes() != encoded:
            path.write_bytes(encoded)


if __name__ == '__main__':
    try:
        generate(*sys.argv[1:])
    except Exception as error:
        source = Path(sys.argv[1])
        revision = subprocess.run(['git', '-C', str(source.parent), 'rev-parse', 'HEAD'],
                                  capture_output=True, text=True).stdout.strip() or 'unknown'
        sys.exit(f'dag-builtins: {source}: {error}; upstream {revision}; see {HERE / "README.md"}')
