// @text timeline_midi_comment_0
// @text timeline_comment_1
(() => Object.fromEntries(uapmd.sequencer.getTrackInfos()
    .flatMap(track => uapmd.timeline.getClips(track.trackId))
    .filter(clip => clip.clipType === 'midi')
    .map(clip => [clip.clipId, uapmd.timeline.getClipUmpEvents(clip.clipId)])))()
