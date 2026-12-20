({clips = [], undo = false}) => {
    const {sequencer, timeline, mutations} = uapmd;
    const finished = jobId => {
        const deadline = Date.now() + 1000;
        let job = mutations.getJob(jobId);
        while (job.state === 'pending' || job.state === 'running') {
            if (Date.now() >= deadline) throw new Error('Event List: the edit took over 1 s');
            // Without the tasks: one of them may open a history step, as a render does.
            __replCall('control.processEvents', {});
            job = mutations.getJob(jobId);
        }
        return job;
    };
    // The open history step of a render would refuse the edit (ADR 0076).
    repl.render.cancel();
    if (undo) {
        if (!sequencer.getHistoryState().canUndo) return 0;
        const job = finished(sequencer.undo().jobId);
        if (job.state !== 'completed') throw new Error(`Event List: ${JSON.stringify(job)}`);
        return 1;
    }
    const begun = sequencer.beginCompound('event-list');
    if (!begun.success) throw new Error(`Event List: ${begun.error}`);
    let failed = null;
    for (const {clipId, remove, add} of clips) {
        // `remove` runs from the highest index, so the indices still to remove stay put.
        for (const index of remove) {
            if (!failed && !timeline.removeUmpEvent(clipId, index))
                failed = `event ${index} of ${clipId} was not removed`;
        }
        for (const {tick, words} of add) {
            if (!failed && !timeline.addUmpEvent(clipId, tick, words))
                failed = `${words} at ${tick} was not added to ${clipId}`;
        }
    }
    const job = finished((failed ? sequencer.cancelCompound() : sequencer.endCompound()).jobId);
    if (failed) throw new Error(`Event List: ${failed}`);
    if (job.state !== 'completed') throw new Error(`Event List: ${JSON.stringify(job)}`);
    return clips.length;
}
