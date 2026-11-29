// One looping Init Saw note, heard by a graph tap on the instrument's output.
// The Rust case checks the drawn guide line and where the newest spectrum is loudest.

// %% prepare track
{
    const synthTrack = 0;
    const patch = include('builtin/lib/patch.js');
    patch.use({track:synthTrack, format:'CLAP', plugin:'Surge XT',
        patch:'patches_factory/Templates/Init Saw.fxp'});
    const {prepareLoopPart, playLoopParts} = include('builtin/lib/loop.js');
    playLoopParts({main:prepareLoopPart(synthTrack, 'l1c')}, 120);
}

// %% open pane
{
    const synthTrack = 0;
    const plugins = include('builtin/lib/plugins.js');
    const track = uapmd.sequencer.getTrackInfos()[synthTrack];
    const instrumentId = plugins.instrumentOn(synthTrack);
    const node = track.nodes.find(node => node.instanceId === instrumentId);
    repl.ui.openExtension('builtin/spectrogram', 'live',
        {trackId:track.trackId, nodeId:node.nodeId, direction:'output', bus:0});
}
