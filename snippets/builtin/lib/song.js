// The song is the clips on the tracks of uapmd's track list; the master track is not one,
// and neither is a clip of a MIDI file written at `outside`.
(() => {
    const mark = '-outside-song';

    // The path for a MIDI file whose clip is on a track but no part of the song: one shown for
    // editing. The clip takes its name from the file, and a saved project keeps the name.
    function outside(path) { return path.replace(/\.mid$/, mark + '.mid'); }

    // The latest end in samples of the song's clips other than `exceptClipIds`, or 0 when
    // there is none.
    function end(exceptClipIds = []) {
        return uapmd.sequencer.getTrackInfos()
            .flatMap(track => uapmd.timeline.getClips(track.trackId))
            .filter(clip => !clip.name.endsWith(mark) && !exceptClipIds.includes(clip.clipId))
            .reduce((last, clip) => Math.max(last, clip.positionSamples + clip.durationSamples), 0);
    }

    // Removes the tempos the clips of files at `outside` left on the master track: they stay
    // when such a clip is removed, and change the tempo of a song that reaches them.
    function removeOutsideTempos() {
        for (const {clipId, name} of uapmd.timeline.getClips(uapmd.timeline.getMasterTrackId())) {
            if (name.includes(mark) && !uapmd.timeline.removeClip(clipId))
                throw new Error('Could not remove clip ' + clipId);
        }
    }

    return {end, outside, removeOutsideTempos};
})();
