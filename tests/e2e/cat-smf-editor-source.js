// `cat-smf-editor-source`: cat-smf-editor's export loaded, its patterns and Song restored and
// played, and an export edited after it not restored (Rust:
// `src/gui/pattern_song/source_regression.rs`, which runs these cells by title).

// %% load
repl.project.load(repl.sourceRoot() + '/tests/fixtures/cat-smf-editor-source.uapmdz');

// %% source
repl.project.catSmfEditorSource().status;

// %% midi clips
// [{trackId, clipId, positionSamples}] of every track's MIDI clips.
uapmd.sequencer.getTrackInfos().flatMap(track => uapmd.timeline.getClips(track.trackId)
    .filter(clip => clip.clipType === 'midi')
    .map(clip => ({trackId: track.trackId, clipId: clip.clipId,
        positionSamples: Math.round(clip.positionSamples)})));

// %% tempo and rate
[uapmd.timeline.getState().tempo, uapmd.sequencer.getSampleRate()];

// %% save edited
// The loaded export with its clip replaced, saved to `stalePath`.
({stalePath}) => {
    const melodyTrack = 0;
    uapmd.sequencer.stopPlayback();
    include('builtin/lib/tutorial.js').replaceMml(melodyTrack, 'gaf', 123);
    repl.project.saveArchive(stalePath);
    return stalePath;
}

// %% load edited
// The load's error, or 'loaded'.
({stalePath}) => {
    try {
        repl.project.load(stalePath);
        return 'loaded';
    } catch (error) {
        return String(error);
    }
}
