// The song is the clips on the tracks of uapmd's track list; the master track is not one.
(() => {
    // The latest end in samples of the song's clips other than `exceptClipIds`, or 0 when
    // there is none.
    function end(exceptClipIds = []) {
        return uapmd.sequencer.getTrackInfos()
            .flatMap(track => uapmd.timeline.getClips(track.trackId))
            .filter(clip => !exceptClipIds.includes(clip.clipId))
            .reduce((last, clip) => Math.max(last, clip.positionSamples + clip.durationSamples), 0);
    }

    return {end};
})();
