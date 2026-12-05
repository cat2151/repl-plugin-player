// Writes the Song (ADR 0062): removes the clips `remove` names from any track with
// `removeClips` (`pattern-remove.js`), makes one clip per entry of `clips` at `tempo`, and
// loops the Song's `loopSamples`. With `play`, it plays from the start. Returns the new
// clips' ids.
({clips, remove, tempo, loopSamples, play}, removeClips) => {
    const {timeline, sequencer} = uapmd;
    removeClips(remove);
    const ids = clips.map(({trackId, positionSamples, durationSamples, events}) => {
        const clipId = timeline.createEmptyMidiClip(trackId, positionSamples, 480, tempo);
        if (!clipId) throw new Error(`Song: could not create a clip on ${trackId}`);
        __replCall('timeline.replaceMidiClip',
            {trackId, clipId, events, durationSamples, removeClipIds: []});
        return clipId;
    });
    if (loopSamples > 0) repl.timeline.setLoop(0, loopSamples);
    else repl.timeline.clearLoop();
    if (play) {
        // `startPlayback` plays from 0. A note starting right after a stop's or jump's flush
        // is silenced (ADR 0033), so the start waits for one audio block after the stop.
        uapmd.audio.setEngineEnabled(true);
        if (timeline.getState().isPlaying) {
            const blocks = () => __remidy_audio_worker_diagnostics().timingCounters.realtimeBlocks;
            sequencer.stopPlayback();
            const stopped = blocks();
            const deadline = Date.now() + 1000;
            while (blocks() === stopped) {
                if (Date.now() > deadline) throw new Error('Song: no audio block for 1 s after stop');
                repl.processEvents();
            }
        }
        sequencer.startPlayback();
    }
    return ids;
}
