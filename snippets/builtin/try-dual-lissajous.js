// %% @text name_try_dual_lissajous
// @search lissajous vectorscope stereo xy phase track 0 delay rhythmic 1 init saw リサジュー ベクトルスコープ ステレオ 位相 トラック 0 ディレイ
{
    const lissajous = 'builtin/lissajous';
    if (repl.ui.enableExtension(lissajous, {
        title:repl.text('dual_lissajous_restart_title'),
        text:repl.text('dual_lissajous_restart_text')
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
        const output = {trackId:track.trackId, direction:'output', bus:0};
        repl.ui.openExtension(lissajous, 'instrument-out', {...output, nodeId:instrumentNode.nodeId});
        repl.ui.openExtension(lissajous, 'delay-out', {...output, nodeId:delayNode.nodeId});
        playLoopParts({main:prepareLoopPart(synthTrack, 'cde l2c')}, 120);
        ({trackIndex:synthTrack, instrumentId:synth.instanceId, effectId:delay.instanceId});
    }
}
