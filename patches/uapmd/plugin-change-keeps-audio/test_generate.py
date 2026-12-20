"""Check the anchors in the generated render-skip-restore engine and the drift guards."""
from pathlib import Path
import runpy

PATCH = Path(__file__).resolve().parent
SOURCE = PATCH.parents[2] / 'target' / 'shim' / 'render-skip-restore' / 'SequencerEngine.cpp'
module = runpy.run_path(str(PATCH / 'generate.py'))
transform = module['transform']

source = SOURCE.read_text(encoding='utf-8')
result = transform(source)
add = result.index(module['FUNCTION'])
body = result[add:result.index('pendingPluginReloadGraph(', add)]
# Every change to the graph and the mix buses is guarded, the listeners are not, and what
# follows them is guarded again.
order = ['mutationGuard(std::in_place, *this)', 'appendPluginNode(', 'reconfigureMixBusContext()',
         'reconfigureOutputAlignmentBuffers()', 'mutationGuard.reset()', 'notifyPluginInstanceAdded(',
         'mutationGuard.emplace(*this)', 'onTrackGraphChanged(', 'callback(instanceId,']
assert [body.index(step) for step in order] == sorted(body.index(step) for step in order)
assert body.count('notifyPluginInstanceAdded(') == 1
# A removed plugin is destroyed once the guard is gone: locals go in reverse order.
remove = result.index('bool SequencerEngineImpl::removePluginInstance(')
body = result[remove:result.index('SequencerEngineImpl::isTrackDirty(', remove)]
assert body.index('deferredDeletions(*this)') < body.index('mutationGuard(*this)') < body.index('removeNodeSimple(')
assert result.count('deferred_plugin_deletions_->push_back(id)') == 1
for changed in [result, source.replace(module['NOTIFY'], ''), source.replace(module['REMOVE'], ''), source + source]:
    try:
        transform(changed)
    except ValueError:
        pass
    else:
        raise AssertionError('Changed or already patched source was accepted')
print('PASS plugin-change-keeps-audio generation and drift guards')
