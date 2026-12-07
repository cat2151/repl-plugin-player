// Test-owned inputs for scripts/smf-source-test.py; the fixture is cat-smf-editor's export.
// %% source
repl.project.catSmfEditorSource();

// %% load
repl.project.load(projectPath);

// %% replace singing load
repl.project.load(singingPath);
repl.project.load(projectPath);

// %% save
repl.project.saveArchive(projectPath);

// %% edit clip
{
    const melodyTrack = 0;
    include('builtin/lib/tutorial.js').replaceMml(melodyTrack, 'gaf', 123);
}

// %% audio clips
uapmd.sequencer.getTrackInfos().flatMap(({trackId}, track) =>
    uapmd.timeline.getClips(trackId).filter(clip => clip.clipType === 'audio').map(clip => ({
        track, position:clip.positionSamples, duration:clip.durationSamples
    })));

// %% sample rate
uapmd.sequencer.getSampleRate();

// %% playing
uapmd.timeline.getState().isPlaying;
