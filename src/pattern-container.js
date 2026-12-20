// The containers of the Pattern list (ADR 0062: a container is a track).
({
    // Adds a track at the end, puts the instrument of `kind` on it, and returns the new
    // track's id.
    create(options) {
        return __replPatchSelect('container', {}, () => this.make(options));
    },

    make({kind}) {
        const sounds = {
            initSaw: {format: 'CLAP', plugin: 'Surge XT', patch: 'patches_factory/Templates/Init Saw.fxp'},
            drumKit: {format: 'CLAP', plugin: 'sforzando', patch: 'Free Sounds/Programs/DSF/Mind Game.sfz'},
        };
        const sound = sounds[kind];
        if (!sound) throw new Error(`Pattern list: no container of the kind ${kind}`);
        const {sequencer} = uapmd;
        const {jobId} = sequencer.addTrack();
        const job = this.settled(jobId, ['pending'], 'the track was not added');
        if (job.state !== 'completed') throw new Error(job.error || 'Pattern list: could not add a track');
        const {trackId} = job.result;
        const track = sequencer.getTrackInfos().findIndex(t => t.trackId === trackId);
        include('builtin/lib/patch.js').use({track, ...sound});
        return trackId;
    },

    // Removes the track `trackId` and its plugins.
    remove({trackId}) {
        const {sequencer} = uapmd;
        const nodes = () => sequencer.getTrackInfos().find(t => t.trackId === trackId)?.nodes ?? [];
        // UAPMD leaves the removal running when the track still holds live plugins.
        for (const node of nodes().filter(n => n.instanceId >= 0)) uapmd.instance(node.instanceId).dispose();
        this.wait(() => nodes().every(n => n.instanceId < 0), 'the plugins were not disposed');
        const job = this.settled(sequencer.removeTrack(trackId).jobId, ['pending', 'running'],
            'the track was not removed');
        if (job.state !== 'completed') throw new Error(job.error || 'Pattern list: could not remove the track');
        return trackId;
    },

    // The job once its state is none of `waiting`, cleared.
    settled(jobId, waiting, what) {
        const {mutations} = uapmd;
        let job;
        this.wait(() => !waiting.includes((job = mutations.getJob(jobId)).state), what);
        mutations.clearJob(jobId);
        return job;
    },

    wait(done, what) {
        const deadline = Date.now() + 5000;
        while (!done()) {
            if (Date.now() > deadline) throw new Error(`Pattern list: ${what} in 5 s`);
            repl.processEvents();
        }
    },
})
