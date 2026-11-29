// Two looping tracks whose notes differ in length: half notes on one, eighths on the other.
// The Rust case drives the DLL track selectors and checks the drawn note widths.

// %% prepare tracks
{
    const longTrack = 0;
    const shortTrack = 1;
    if (uapmd.sequencer.getTrackInfos().length <= shortTrack) {
        const job = uapmd.sequencer.addTrack();
        if (job.state !== 'completed') throw new Error('Could not add the second note flow track');
    }
    const patch = include('builtin/lib/patch.js');
    for (const track of [longTrack, shortTrack]) {
        patch.use({track, format:'CLAP', plugin:'Surge XT',
            patch:'patches_factory/Templates/Init Saw.fxp'});
    }
    const {prepareLoopPart, playLoopParts} = include('builtin/lib/loop.js');
    playLoopParts({
        long:prepareLoopPart(longTrack, 'l2cg'),
        short:prepareLoopPart(shortTrack, 'cdefgab<c')
    }, 120);
}

// %% open panes
{
    const longTrack = 0;
    const shortTrack = 1;
    const tracks = uapmd.sequencer.getTrackInfos();
    repl.ui.openExtension('builtin/note-flow', 'left', {trackId:tracks[longTrack].trackId});
    repl.ui.openExtension('builtin/note-flow', 'right', {trackId:tracks[shortTrack].trackId});
}
