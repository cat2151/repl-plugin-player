// @text timeline_midi_comment_0
// @text timeline_comment_1
(ids => Object.fromEntries((ids || uapmd.sequencer.getTrackInfos()
    .flatMap(track => uapmd.timeline.getClips(track.trackId))
    .filter(clip => clip.clipType === 'midi')
    .map(clip => clip.clipId))
    .map(id => [id, uapmd.timeline.getClipUmpEvents(id)])))
