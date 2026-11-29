// %% @text name_try_dual_scope
// @search scope oscilloscope track 0 delay rhythmic 1 init saw 波形 オシロスコープ トラック 0 ディレイ
{
    const scope = 'builtin/scope';
    if (repl.ui.enableExtension(scope, {
        title:repl.text('dual_scope_restart_title'),
        text:repl.text('dual_scope_restart_text')
    })) {
        const synthTrack = 0;
        const demo = include('builtin/lib/tutorial.js');
        const effect = include('builtin/lib/effect.js');
        const {prepareLoopPart, playLoopParts} = include('builtin/lib/loop.js');
        const delayPreset = 'Delay/Rhythmic 1.srgfx';
        demo.reset();
        const synth = demo.prepareInstrument({track:synthTrack, format:'CLAP', plugin:'Surge XT',
            patch:'patches_factory/Templates/Init Saw.fxp'});
        const delay = effect.use({track:synthTrack, format:'CLAP', plugin:'Surge XT Effects',
            preset:delayPreset, value:delayPreset});
        const track = uapmd.sequencer.getTrackInfos()[synthTrack];
        const instrumentNode = track.nodes.find(node => node.instanceId === synth.instanceId);
        const delayNode = track.nodes.find(node => node.instanceId === delay.instanceId);
        const output = {trackId:track.trackId, direction:'output', bus:0, midiNodeId:instrumentNode.nodeId};
        repl.ui.openExtension(scope, 'instrument-out', {...output, nodeId:instrumentNode.nodeId});
        repl.ui.openExtension(scope, 'delay-out', {...output, nodeId:delayNode.nodeId});
        playLoopParts({main:prepareLoopPart(synthTrack, 'cde l2c')}, 120);
        ({trackIndex:synthTrack, instrumentId:synth.instanceId, effectId:delay.instanceId});
    }
}
