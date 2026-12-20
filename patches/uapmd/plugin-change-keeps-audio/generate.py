"""Let the engine go on sounding while an added plugin is read and a removed one destroyed."""
from pathlib import Path
import sys

FUNCTION = '    void SequencerEngineImpl::addPluginToTrack(int32_t trackIndex,'
GUARD = ('                StructureMutationGuard mutationGuard(*this);\n'
         '                if (targetMaster) {\n')
NOTIFY = ('                notifyPluginInstanceAdded(instanceId, *instance);\n'
          '                reconfigureMixBusContext();\n'
          '                reconfigureOutputAlignmentBuffers();\n')
OPTIONAL = GUARD.replace('StructureMutationGuard mutationGuard(*this);',
                         'std::optional<StructureMutationGuard> mutationGuard(std::in_place, *this);')
UNGUARDED = ('                reconfigureMixBusContext();\n'
             '                reconfigureOutputAlignmentBuffers();\n'
             '                // plugin-change-keeps-audio: the graph is whole, and the listeners read every\n'
             '                // parameter and the state, which a guard would turn into silence.\n'
             '                mutationGuard.reset();\n'
             '                notifyPluginInstanceAdded(instanceId, *instance);\n'
             '                mutationGuard.emplace(*this);\n')

DEPTH = '        uint32_t structure_mutation_depth_{}; // serialized control thread only\n'
DEFERRED = ('        // plugin-change-keeps-audio: where a removed node leaves its plugin, when set.\n'
            '        std::vector<int32_t>* deferred_plugin_deletions_{}; // serialized control thread only\n')
DELETE = ('                plugin->bypassed(true);\n'
          '            plugin_host->deletePluginInstance(id);\n')
DEFER = ('                plugin->bypassed(true);\n'
         '            if (deferred_plugin_deletions_)\n'
         '                deferred_plugin_deletions_->push_back(id);\n'
         '            else\n'
         '                plugin_host->deletePluginInstance(id);\n')
REMOVE = ('        StructureMutationGuard mutationGuard(*this);\n'
          '        if (!isOnTrackFreezeRenderStepThread() &&\n'
          '            frozen_track_manager_->isInstanceBusy(instanceId))\n')
RELEASE = ('        // plugin-change-keeps-audio: outlives the guard, as a plugin may take long to destroy.\n'
           '        struct DeferredDeletions {\n'
           '            SequencerEngineImpl& engine;\n'
           '            std::vector<int32_t> ids{};\n'
           '            explicit DeferredDeletions(SequencerEngineImpl& e) : engine(e) {\n'
           '                engine.deferred_plugin_deletions_ = &ids;\n'
           '            }\n'
           '            ~DeferredDeletions() {\n'
           '                engine.deferred_plugin_deletions_ = nullptr;\n'
           '                for (const auto id : ids)\n'
           '                    engine.plugin_host->deletePluginInstance(id);\n'
           '            }\n'
           '        } deferredDeletions(*this);\n')


def transform(text):
    if 'plugin-change-keeps-audio' in text:
        raise ValueError('source is already patched')
    for anchor in (FUNCTION, GUARD, NOTIFY, DEPTH, DELETE, REMOVE):
        if text.count(anchor) != 1:
            raise ValueError(f'anchor must occur once ({text.count(anchor)}): {anchor!r}')
    if not text.index(FUNCTION) < text.index(GUARD) < text.index(NOTIFY):
        raise ValueError('anchors are out of order')
    for anchor, changed in ((GUARD, OPTIONAL), (NOTIFY, UNGUARDED), (DEPTH, DEPTH + DEFERRED),
                            (DELETE, DEFER), (REMOVE, RELEASE + REMOVE)):
        text = text.replace(anchor, changed)
    return '#include <optional>\n' + text


def main():
    source, output = map(Path, sys.argv[1:3])
    revision = sys.argv[3] if len(sys.argv) > 3 else 'unknown'
    try:
        result = transform(source.read_text(encoding='utf-8'))
        output.parent.mkdir(parents=True, exist_ok=True)
        if not output.exists() or output.read_text(encoding='utf-8') != result:
            output.write_text(result, encoding='utf-8')
    except (OSError, ValueError) as error:
        raise SystemExit(f'plugin-change-keeps-audio: {source}: {error}; upstream {revision}; '
                         f'see {Path(__file__).with_name("README.md")}') from error


if __name__ == '__main__':
    main()
