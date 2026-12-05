// Removes the clips `ids` names from any track without leaving their notes sounding: a clip
// removed alone leaves the notes it started held (ADR 0042). Each track's clips go in one
// `replaceMidiClip`, which flushes the track, and the emptied clip it keeps goes after.
(ids) => {
    const {timeline, sequencer} = uapmd;
    for (const {trackId} of sequencer.getTrackInfos()) {
        const [kept, ...rest] = timeline.getClips(trackId)
            .map(clip => clip.clipId).filter(id => ids.includes(id));
        if (kept === undefined) continue;
        __replCall('timeline.replaceMidiClip', {trackId, clipId: kept,
            events: [{tick: 0, words: [0]}], durationSamples: 1, removeClipIds: rest});
        timeline.removeClip(kept);
    }
}
