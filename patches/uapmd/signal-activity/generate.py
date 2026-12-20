"""Add signal activity taps to the existing generated realtime graph sources."""
from pathlib import Path
import sys


def replace(text, anchor, replacement):
    count = text.count(anchor)
    if count != 1:
        raise ValueError(f'expected one anchor, got {count}: {anchor!r}')
    return text.replace(anchor, replacement)


def adjacent(text, anchor, extra, *, before=False):
    return replace(text, anchor, extra + anchor if before else anchor + extra)


def engine(text):
    text = adjacent(text, '            if (capturePeaks)\n'
                          '                track->captureOutputPeaks(*ctx, trackFrameCount);\n',
                    '            if (!offline && !prerollActive) repl_signal_activity::mixer(track, *ctx);\n')
    # The call alone: later upstream revisions also use its status.
    text = replace(text, 'master_track_->graph().processAudio(*masterCtx)',
                   'repl_signal_activity::master(!offline && !prerollActive, master_track_.get(),\n'
                   '                                          master_track_->graph(), *masterCtx)')
    text = adjacent(text, '            if (capturePeaks)\n'
                          '                master_track_->captureOutputPeaks(*masterCtx, trackFrameCount);\n',
                    '            if (!offline && !prerollActive) repl_signal_activity::mixer(master_track_.get(), *masterCtx);\n')
    return adjacent(text, '        } else if (mixCtx && process.audioOutBusCount() > 0) {\n',
                    '            if (!offline && !prerollActive) repl_signal_activity::mixer(nullptr, *mixCtx);\n')


def audio(source='node', buffer='process', node_id=None, indent=8):
    node = '' if node_id is None else f', {node_id}->nodeId().c_str()'
    return f'{" " * indent}repl_signal_activity::graphAudio(this, repl_signal_activity::{source}, {buffer}{node});\n'


def serial_event(direction, *, check_bypass=False):
    spaces = ' ' * 16
    result = f'{spaces}if (!bypassed)\n' if check_bypass else ''
    indent = spaces + (' ' * 4 if check_bypass else '')
    group = ', group' if direction == 'In' else ''
    return (result + f'{indent}repl_signal_activity::event(this, repl_signal_activity::serial{direction}put, '
                     f'instanceId, process.event{direction}(), process.frameCount(), 0{group});\n')


def simple(text):
    text = adjacent(text, '        auto& nodes = *access;\n\n        if (nodes.empty()) {\n',
                    audio('input'), before=True)
    text = adjacent(text, '                bool bypassed = pluginNode->bypassed();\n', serial_event('In', check_bypass=True))
    text = adjacent(text, '                    repl_node_scope::tap(this, pluginNode->nodeId(), process, false);\n',
                    audio(node_id='pluginNode', indent=20))
    text = adjacent(text, '\n                repl_node_scope::tap(this, pluginNode->nodeId(), process, false);\n',
                    audio(node_id='pluginNode', indent=16) + serial_event('Out'))
    return adjacent(text, '                auto status = node->processAudio(process);\n'
                          '                if (status != 0)\n                    return status;\n',
                    audio(node_id='node', indent=16))


def routed_event(text, anchor, buffer, indent):
    spaces = ' ' * indent
    # Observe only the messages appended by this connection, after filtering.
    return replace(text, anchor, f'{spaces}const auto offset = {buffer}.position();\n'
                   + anchor + f'{spaces}repl_signal_activity::event(this, repl_signal_activity::connection, connection.id, {buffer}, '
                              'process.frameCount(), offset);\n')


def dag(text):
    text = adjacent(text, '        if (state.nodes.empty() && state.builtin_nodes.empty()) {\n',
                    audio('input'), before=True)
    text = adjacent(text, '                const bool bypassed = instance && instance->bypassed();\n',
                    serial_event('In', check_bypass=True))
    text = adjacent(text, '                repl_node_scope::tap(this, pluginNode->nodeId(), process, false);\n',
                    audio(node_id='pluginNode', indent=16) + serial_event('Out', check_bypass=True))
    text = adjacent(text, '                    const auto status = state.builtin_nodes[i]->processAudio(process);\n'
                          '                    if (status != 0)\n                        return status;\n',
                    audio(node_id='state.builtin_nodes[i]', indent=20))
    text = adjacent(text, '                auto status = runtime.node->processAudio(runtime.process);\n'
                          '                if (status != 0)\n                    return status;\n            }\n',
                    audio(buffer='runtime.process', node_id='runtime.node', indent=12))
    text = adjacent(text, '                node->processAudio(process);\n',
                    audio(node_id='node', indent=16))
    text = routed_event(text, '                    appendEventsForGroup(runtime.process.eventIn(), process.eventIn(), group);\n',
                        'runtime.process.eventIn()', 20)
    text = routed_event(text, '                appendEventBytes(\n'
                              '                    runtime.process.eventIn(),\n'
                              '                    static_cast<const uint8_t*>(sourceRuntimeIt->second->process.eventOut().getMessages()),\n'
                              '                    sourceRuntimeIt->second->process.eventOut().position());\n',
                        'runtime.process.eventIn()', 16)
    text = routed_event(text, '                appendEventBytes(process.eventOut(),\n'
                              '                                 static_cast<const uint8_t*>(process.eventIn().getMessages()),\n'
                              '                                 process.eventIn().position());\n',
                        'process.eventOut()', 16)
    return routed_event(text, '            appendEventBytes(process.eventOut(),\n'
                              '                             static_cast<const uint8_t*>(eventOut.getMessages()), eventOut.position());\n',
                        'process.eventOut()', 12)


def main():
    output, revision, *inputs = sys.argv[1:]
    header = Path(__file__).with_name('observer.hpp').resolve().as_posix()
    for source, transform in zip(map(Path, inputs), (engine, simple, dag), strict=True):
        try:
            text = source.read_text(encoding='utf-8')
            if transform is engine:
                worker = source.with_name('AudioWorkers.hpp').resolve().as_posix()
                text = replace(text, '#include "AudioWorkers.hpp"', f'#include "{worker}"')
            result = f'#include "{header}"\n' + transform(text)
            target = Path(output) / source.name
            target.parent.mkdir(parents=True, exist_ok=True)
            if not target.exists() or target.read_text(encoding='utf-8') != result:
                target.write_text(result, encoding='utf-8')
        except (OSError, ValueError) as error:
            raise SystemExit(f'signal-activity: {source}: {error}; upstream {revision}; '
                             f'see {Path(__file__).with_name("integration.md")}') from error


if __name__ == '__main__':
    main()
