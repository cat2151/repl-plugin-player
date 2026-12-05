// Loops one pattern alone as a new clip at 0 on its track (ADR 0062), the way the
// arpeggiator loops its clip, and returns the clip's id. `events` end with the NOOP that
// keeps the clip `ticks` long; `remove` are the clips it takes the place of, on any track,
// which `removeElsewhere` (`pattern-remove.js`) takes off the other tracks.
({trackId, events, ticks, remove}, removeElsewhere) => {
    const {timeline, sequencer} = uapmd;
    const tempo = timeline.getState().tempo;
    const samples = Math.round(ticks / 480 * 60 / tempo * sequencer.getSampleRate());
    const here = new Set(timeline.getClips(trackId).map(clip => clip.clipId));
    // `replaceMidiClip` removes clips of its own track only.
    removeElsewhere(remove.filter(id => !here.has(id)));
    const clipId = timeline.createEmptyMidiClip(trackId, 0, 480, tempo);
    if (!clipId) throw new Error('Pattern list: could not create the audition clip');
    __replCall('timeline.replaceMidiClip', {trackId, clipId, events, durationSamples:samples,
        removeClipIds:remove.filter(id => here.has(id))});
    repl.timeline.setLoop(0, samples);
    uapmd.audio.setEngineEnabled(true);
    if (!timeline.getState().isPlaying) sequencer.startPlayback();
    return clipId;
}
