// Writes the Song (ADR 0062): removes the clips `remove` names from any track with
// `removeClips` (`pattern-remove.js`), makes one clip per entry of `clips` at `tempo`, and
// loops the samples from `loop[0]` to `loop[1]`, or nothing when they are none. With `play`,
// seconds into the Song, it plays from there. Returns the new clips' ids.
({clips, remove, tempo, loop: [loopStart, loopEnd], play}, removeClips) => {
    const {timeline, sequencer} = uapmd;
    removeClips(remove);
    const ids = clips.map(({trackId, positionSamples, durationSamples, events}) => {
        const clipId = timeline.createEmptyMidiClip(trackId, positionSamples, 480, tempo);
        if (!clipId) throw new Error(`Song: could not create a clip on ${trackId}`);
        __replCall('timeline.replaceMidiClip',
            {trackId, clipId, events, durationSamples, removeClipIds: []});
        return clipId;
    });
    if (loopEnd > loopStart) repl.timeline.setLoop(loopStart, loopEnd);
    else repl.timeline.clearLoop();
    if (play !== null) {
        // A note starting right after a stop's or jump's flush is silenced (ADR 0033), so each
        // of them waits for the audio block that takes it; a stopped transport resumes at the
        // jumped position.
        const blocks = () => __remidy_audio_worker_diagnostics().timingCounters.realtimeBlocks;
        const nextBlock = () => {
            const before = blocks();
            const deadline = Date.now() + 1000;
            while (blocks() === before) {
                if (Date.now() > deadline) throw new Error('Song: no audio block in 1 s');
                repl.processEvents();
            }
        };
        uapmd.audio.setEngineEnabled(true);
        if (timeline.getState().isPlaying) {
            sequencer.stopPlayback();
            nextBlock();
        }
        sequencer.jumpPlayback(play);
        nextBlock();
        sequencer.resumePlayback();
    }
    return ids;
}
