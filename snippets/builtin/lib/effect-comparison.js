// Play a loop through an effect and open one comparison of its input and output.
(({view, instrument, effect, phrase, bpm}) => {
    if (!repl.ui.enableExtension(view, {
        title:repl.text('effect_comparison_restart_title'),
        text:repl.text('effect_comparison_restart_text')
    })) return;

    const demo = include('builtin/lib/tutorial.js');
    const {prepareLoopPart, playLoopParts} = include('builtin/lib/loop.js');
    demo.reset();
    demo.prepareInstrument(instrument);
    const {instanceId} = include('builtin/lib/effect.js').use({...effect, track:instrument.track});
    const track = uapmd.sequencer.getTrackInfos()[instrument.track];
    const node = track.nodes.find(node => node.instanceId === instanceId);
    const port = {trackId:track.trackId, nodeId:node.nodeId, bus:0};

    playLoopParts({main:prepareLoopPart(instrument.track, phrase)}, bpm);
    repl.ui.openExtension(view, 'comparison-demo', {
        pre:{...port, direction:'input'},
        post:{...port, direction:'output'}
    });
})
