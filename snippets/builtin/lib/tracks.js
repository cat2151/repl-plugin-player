// uapmd names a track by its trackId; cells and lib name it by its track number,
// the track's position in uapmd's track list.
(() => {
    function info(index) {
        const track = Number.isInteger(index) ? uapmd.sequencer.getTrackInfos()[index] : undefined;
        if (!track) throw new Error(repl.text('patch_browse_00', {track:index}));
        return track;
    }

    function idOf(index) {
        return info(index).trackId;
    }

    // The trackId of track `index`, after adding tracks until there is one.
    function ensure(index) {
        const deadline = Date.now() + 10000;
        while (Number.isInteger(index) && uapmd.sequencer.getTrackInfos().length <= index) {
            const {jobId} = uapmd.sequencer.addTrack();
            let job;
            while ((job = uapmd.mutations.getJob(jobId)).state === 'pending') {
                if (Date.now() >= deadline) throw new Error('Adding a track timed out');
                repl.processEvents();
            }
            uapmd.mutations.clearJob(jobId);
            if (job.state !== 'completed') throw new Error(job.error || 'Could not add a track');
        }
        return idOf(index);
    }

    return {idOf, info, ensure};
})();
