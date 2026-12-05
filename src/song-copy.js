// Gives each Song clip of `clips` the events of its pattern after an edit of another
// placement of it (ADR 0065). `replaceMidiClip` keeps the clip's id and stays out of the
// undo history, so an undo takes back the edit and not this copy.
({clips}) => {
    for (const {trackId, clipId, events, durationSamples} of clips)
        __replCall('timeline.replaceMidiClip',
            {trackId, clipId, events, durationSamples, removeClipIds: []});
    return clips.length;
}
