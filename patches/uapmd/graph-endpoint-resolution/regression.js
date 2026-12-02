// Exercise the timeline command and its history on a built-in graph node.
// %% built-in graph endpoint
{
    const timeline = uapmd.timeline;
    const sequencer = uapmd.sequencer;
    const track = sequencer.getTrackInfos()[0].trackId;
    const check = (condition, message) => { if (!condition) throw new Error(message); };
    check(timeline.ensureDagGraph(track), 'DAG unavailable');

    const gain = {type:'plugin', nodeId:'builtin:track_gain', instanceId:-1, busIndex:0};
    const input = {type:'graphInput', nodeId:'graph:input', busIndex:0};
    const edges = () => {
        const result = timeline.getTrackGraphConnections(track);
        check(result.success, result.error);
        return result.connections;
    };
    const incoming = () => edges().find(edge => edge.busType === 'audio'
        && edge.source.type === input.type && edge.source.busIndex === input.busIndex
        && edge.target.nodeId === gain.nodeId && edge.target.busIndex === gain.busIndex);
    const remove = edge => {
        const result = timeline.disconnectTrackGraphConnection(track, edge.id);
        check(result.success, result.error);
    };
    const finish = job => {
        const deadline = Date.now() + 10000;
        for (;;) {
            const result = uapmd.mutations.getJob(job.jobId);
            if (result.state === 'completed') return;
            check(result.state === 'pending' || result.state === 'running', result.error || result.state);
            check(Date.now() < deadline, 'Graph history operation timed out');
            __replCall('control.processEvents', {});
        }
    };

    const existing = incoming();
    if (existing) remove(existing);
    const connection = timeline.connectTrackGraph(track, 'audio', input, gain);
    check(connection.success, connection.error);
    check(incoming()?.target.instanceId === -1, 'Built-in endpoint was not preserved');
    remove(incoming());
    check(!incoming(), 'Disconnect did not remove the gain connection');
    finish(sequencer.undo());
    check(incoming()?.target.instanceId === -1, 'Undo did not restore the gain connection');
    finish(sequencer.redo());
    check(!incoming(), 'Redo did not remove the gain connection');

    const before = JSON.stringify(edges());
    const missing = timeline.connectTrackGraph(track, 'audio', input, {...gain, nodeId:'missing:gain'});
    check(!missing.success && JSON.stringify(edges()) === before, 'Missing endpoint changed the graph');
    'Built-in endpoint connection, undo, redo and missing-node rejection passed';
}
