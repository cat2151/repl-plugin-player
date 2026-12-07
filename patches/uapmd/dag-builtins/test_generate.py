"""Exercise deterministic generation and rejection without changing the checkout."""
import importlib.util
from pathlib import Path
import sys
import tempfile

sys.dont_write_bytecode = True
spec = importlib.util.spec_from_file_location('repair', Path(__file__).with_name('generate.py'))
repair = importlib.util.module_from_spec(spec)
spec.loader.exec_module(repair)
source = Path(sys.argv[1])
engine = Path(sys.argv[2]) if len(sys.argv) > 2 else None
engine_before = engine.read_bytes() if engine else None
before = source.read_bytes()
with tempfile.TemporaryDirectory(prefix='repl-dag-builtins-') as temporary:
    work = Path(temporary)
    output = work / 'generated/graph.cpp'
    repair.generate(source, output, engine_source=engine)
    generated = output.read_bytes()
    assert b'return repl_dag::appendEventsForGroup(dst, src, group);' in generated
    stamp = output.stat().st_mtime_ns
    repair.generate(source, output, engine_source=engine)
    assert output.read_bytes() == generated and output.stat().st_mtime_ns == stamp
    assert source.read_bytes() == before
    if engine:
        assert engine.read_bytes() == engine_before
        engine_output = output.parent / engine.name
        engine_generated = engine_output.read_bytes()
        assert b'repl_dag::processingGroup' in engine_generated
        assert engine_generated.count(b'explicit_group_assignments_.erase(instanceId);') == 2
        if b'void discardPluginReloadGraphs(SequencerEngine& engine) {' in engine_before:
            assert (b'track->removeInstance(plugin.id);\n'
                    b'                impl->explicit_group_assignments_.erase(plugin.id);') in engine_generated
            assert b'engine.explicit_group_assignments_.erase(plugin->id);' not in engine_generated
        if b'#include "RenderBlockPacing.hpp"' in engine_before:
            pacing_header = (engine.parent / 'RenderBlockPacing.hpp').resolve().as_posix()
            assert f'#include "{pacing_header}"'.encode() in engine_generated
            assert b'waitForRenderBlock(*step.nextBlockTime, shouldCancel)' in engine_generated
    drift = work / 'input/upstream.cpp'
    drift.parent.mkdir()
    header = source.parent / 'AudioPluginNodeImpl.hpp'
    comment = b'// Unrelated upstream comment\n'
    drift.write_bytes(before + b'\n' + comment)
    repair.generate(drift, output, header, engine)
    generated = output.read_bytes()
    assert generated.endswith(comment)
    drift.write_bytes(drift.read_bytes().replace(b'if (group == 0xFF || msgGroup == group)',
                                                b'if (msgGroup == group)', 1))
    try:
        repair.generate(drift, output, header, engine)
        raise AssertionError('accepted changed graph replacement block')
    except ValueError as error:
        assert 'expected one occurrence' in str(error) and 'appendEventsForGroup' in str(error)
    assert output.read_bytes() == generated
    if engine:
        drift_engine = work / 'input' / engine.name
        drift_engine.write_bytes(engine_before + b'\n' + comment)
        repair.generate(source, output, engine_source=drift_engine)
        generated = output.read_bytes()
        engine_generated = engine_output.read_bytes()
        assert engine_generated.endswith(comment)
        if b'void discardPluginReloadGraphs(SequencerEngine& engine) {' in engine_before:
            anchor, condition = (b'track->removeInstance(plugin.id);',
                                 'expected one removal of an unloaded instance')
        else:
            anchor, condition = b'plugin_instances_.erase(instanceId);', 'expected two permanent instance removals'
        drift_engine.write_bytes(drift_engine.read_bytes().replace(anchor, b'// removal changed', 1))
        try:
            repair.generate(source, output, engine_source=drift_engine)
            raise AssertionError('accepted changed engine removal')
        except ValueError as error:
            assert condition in str(error)
        assert output.read_bytes() == generated and engine_output.read_bytes() == engine_generated
print('PASS: deterministic generation, preserved unrelated changes, and rejection without partial output')
