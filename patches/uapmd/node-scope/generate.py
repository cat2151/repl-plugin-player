"""Install read-only realtime taps at the plugin boundaries of both graph types."""
from pathlib import Path
import re
import sys


def replace(text, anchor, replacement):
    if text.count(anchor) != 1:
        raise ValueError(f'expected exactly one occurrence of {anchor!r}')
    return text.replace(anchor, replacement)


def with_observer(text):
    return f'#include "{Path(__file__).with_name("observer.hpp").as_posix()}"\n' + text


def engine(text, _source):
    text, count = re.subn(r'^#include "[^"\n]*/AudioWorkers\.hpp"$',
                          '#include "AudioWorkers.hpp"', text, flags=re.MULTILINE)
    if count != 1:
        raise ValueError('expected one include of the upstream AudioWorkers.hpp')
    anchor = '            if (parallel) {\n                auto& job = audio_workers_.job(i);'
    text = replace(text, anchor,
                   '            const auto* observedTrack = !offline && processingGraph == &tracks_[i]->graph()\n'
                   '                ? tracks_[i].get() : nullptr;\n' + anchor)
    text = replace(text, 'processingGraph : nullptr, &tp, 0, 0};',
                   'processingGraph : nullptr, &tp, 0, 0, observedTrack};')
    return replace(text, 'processingGraph->processAudio(tp);',
                   'repl_node_scope::process(observedTrack, 0, *processingGraph, tp);')


def worker(text, _source):
    text = replace(text, '    int32_t status{};\n};',
                   '    int32_t status{};\n    const SequencerTrack* scope_track{};\n};')
    text = replace(text, 'job.status = job.graph->processAudio(*job.context);',
                   'job.status = repl_node_scope::process(job.scope_track, participant, *job.graph, *job.context);')
    text = replace(text, 'std::array<ParticipantProgress, 33> progress_{};',
                   'static_assert(repl_node_scope::output_reader == 33);\n'
                   '    std::array<ParticipantProgress, 33> progress_{};')
    return replace(text, '#include <uapmd-engine/uapmd-engine.hpp>',
                   f'#include <uapmd-engine/uapmd-engine.hpp>\n{with_observer("").rstrip()}')


def checked_copy(anchor):
    def transform(text, _source):
        replace(text, anchor, anchor)
        return text
    return transform


def tap(node, context, input_bus, indent):
    return (f'{indent}repl_node_scope::tap(this, {node}->nodeId(), '
            f'{context}, {str(input_bus).lower()});\n')


def simple(text, source):
    text = replace(text, '#include "AudioPluginNodeImpl.hpp"',
                   f'#include "{source.with_name("AudioPluginNodeImpl.hpp").as_posix()}"')
    branch = '                bool bypassed = pluginNode->bypassed();\n'
    text = replace(text, branch, tap('pluginNode', 'process', True, ' ' * 16) + branch)
    copy = '                    process.copyInputsToOutputs();\n'
    text = replace(text, copy, copy + tap('pluginNode', 'process', False, ' ' * 20))
    end = '                auto status = pluginNode->processAudio(process);\n                if (status != 0)\n                    return status;\n'
    return with_observer(replace(text, end, end + tap('pluginNode', 'process', False, ' ' * 16)))


def dag(text, _source):
    serial = '                if (bypassed)\n'
    text = replace(text, serial, tap('pluginNode', 'process', True, ' ' * 16) + serial)
    advance = '                if (i + 1 < state.nodes.size() || !state.builtin_nodes.empty())\n'
    text = replace(text, advance, tap('pluginNode', 'process', False, ' ' * 16) + '\n' + advance)
    custom = '                repl_dag::normalizeInstanceGroup(runtime.process.eventIn(), group);\n'
    text = replace(text, custom, custom + tap('pluginNode', 'runtime.process', True, ' ' * 16))
    end = '                    auto status = pluginImpl->processAudio(runtime.process);\n                    if (status != 0)\n                        return status;\n                }\n'
    return with_observer(replace(text, end, end + tap('pluginNode', 'runtime.process', False, ' ' * 16)))


def main():
    output, revision, *paths = sys.argv[1:]
    transforms = (
        engine, worker, checked_copy('#include "AudioTrackWorkerPool.hpp"'),
        checked_copy('#include "AudioWorkers.hpp"'), simple, dag,
    )
    for path, transform in zip(paths, transforms, strict=True):
        source = Path(path)
        try:
            result = transform(source.read_text(encoding='utf-8'), source)
            target = Path(output) / source.name
            target.parent.mkdir(parents=True, exist_ok=True)
            if not target.exists() or target.read_text(encoding='utf-8') != result:
                target.write_text(result, encoding='utf-8')
        except (OSError, ValueError) as error:
            raise SystemExit(f'node-scope: {source}: {error}; upstream {revision}; '
                             f'see {Path(__file__).with_name("integration.md")}') from error


if __name__ == '__main__':
    main()
