"""Check the anchor in the generated signal-activity engine, idempotent output and drift guards."""
from pathlib import Path
import runpy

PATCH = Path(__file__).resolve().parent
SOURCE = PATCH.parents[2] / 'target' / 'shim' / 'signal-activity' / 'SequencerEngine.cpp'
transform = runpy.run_path(str(PATCH / 'generate.py'))['transform']

source = SOURCE.read_text(encoding='utf-8')
result = transform(source)
# The skip is the first statement of the state loop in restoreOfflineTrackPlugins, so the
# processing mode is still restored after it.
restore = result.index('std::string SequencerEngineImpl::restoreOfflineTrackPlugins(')
skip = result.index('if (repl_render_skip_restore::active)')
assert restore < skip < result.index('loadStateSync(state)', restore)
assert skip < result.index('plugin_processing_mode->restore()', restore)
assert result.count('repl_render_skip_restore::active') == 1
assert transform(source) == result
for changed in [result, source.replace('session.plugin_states) {', 'session.states) {'), source + source]:
    try:
        transform(changed)
    except ValueError:
        pass
    else:
        raise AssertionError('Changed or already patched source was accepted')
print('PASS render-skip-restore generation and drift guards')
