// Two live Init Saw voices at different pitches, heard by independent graph taps.
// The Rust case drives the DLL input selectors and checks where each spectrum peaks.

// %% open second pane
{
    repl.ui.openExtension('builtin/spectrum', 'right');
}

// %% prepare tracks
{
    const lowTrack = 0;
    const highTrack = 1;
    if (uapmd.sequencer.getTrackInfos().length <= highTrack) {
        const job = uapmd.sequencer.addTrack();
        if (job.state !== 'completed') throw new Error('Could not add the second spectrum track');
    }
    const patch = include('builtin/lib/patch.js');
    for (const track of [lowTrack, highTrack]) {
        patch.use({track, format:'CLAP', plugin:'Surge XT',
            patch:'patches_factory/Templates/Init Saw.fxp'});
    }
}

// %% play both tracks
{
    const lowTrack = 0;
    const highTrack = 1;
    const plugins = include('builtin/lib/plugins.js');
    uapmd.audio.setEngineEnabled(true);
    uapmd.sequencer.sendNoteOn(plugins.instrumentOn(lowTrack), 45);
    uapmd.sequencer.sendNoteOn(plugins.instrumentOn(highTrack), 81);
}
