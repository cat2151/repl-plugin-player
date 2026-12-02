"""Check the tap positions against the existing node-scope build inputs."""
from pathlib import Path
import runpy
import unittest


PATCH = Path(__file__).resolve().parent
INPUTS = PATCH.parents[2] / 'target' / 'shim' / 'node-scope'
GENERATOR = runpy.run_path(str(PATCH / 'generate.py'))


class SignalActivityTaps(unittest.TestCase):
    def generate(self, transform, source):
        return GENERATOR[transform]((INPUTS / source).read_text(encoding='utf-8'))

    def test_samples_are_taken_at_source_and_mixer_boundaries(self):
        simple = self.generate('simple', 'AudioPluginGraph.cpp')
        self.assertLess(simple.index('graphAudio(this, repl_signal_activity::input'),
                        simple.index('process.clearAudioOutputs();'))
        self.assertIn('process.copyInputsToOutputs();\n'
                      '                    repl_node_scope::tap(this, pluginNode->nodeId(), process, false);\n'
                      '                    repl_signal_activity::graphAudio', simple)
        engine = self.generate('engine', 'SequencerEngine.cpp')
        self.assertLess(engine.index('track->applyOutputPanners(*ctx'),
                        engine.index('repl_signal_activity::mixer(track, *ctx)'))
        self.assertLess(engine.index('repl_signal_activity::mixer(master_track_.get(), *masterCtx)'),
                        engine.index('accumulateAudioBus(process, 0, *masterCtx'))

    def test_custom_ump_links_observe_only_the_appended_bytes(self):
        dag = self.generate('dag', 'AudioPluginFullDAGraph.cpp')
        self.assertRegex(dag, r'const auto offset = runtime\.process\.eventIn\(\)\.position\(\);\s+'
                              r'appendEventsForGroup\([^\n]+\);\s+'
                              r'repl_signal_activity::event\(this, repl_signal_activity::connection, '
                              r'connection.id, runtime.process.eventIn\(\), process.frameCount\(\), offset\);')
        self.assertEqual(dag.count('repl_signal_activity::connection, connection.id'), 4)

    def test_upstream_changes_to_a_tap_anchor_fail_configuration(self):
        source = (INPUTS / 'SequencerEngine.cpp').read_text(encoding='utf-8')
        altered = source.replace('master_track_->graph().processAudio(*masterCtx);',
                                 'master_track_->graph().processAudio(*replacement);')
        self.assertNotEqual(source, altered)
        with self.assertRaisesRegex(ValueError, 'expected one anchor, got 0'):
            GENERATOR['engine'](altered)


if __name__ == '__main__':
    unittest.main()
