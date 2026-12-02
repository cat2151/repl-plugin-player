({instance, file, patch, trackId, master, replacement}) => {
    const plugins = include('builtin/lib/plugins.js');
    if (!replacement) {
        plugins.loadState(instance, file, patch);
        return instance;
    }

    const timeline = uapmd.timeline;
    const sequencer = uapmd.sequencer;
    const track = master ? timeline.getMasterTrackId() : trackId;
    const ports = instanceId => __replCall('signalGraph.nodePorts', {instanceId});
    const pending = () => __replCall('signalGraph.pendingPluginMutations', {});
    const check = result => {
        if (!result.success) throw new Error(result.error || repl.text('signal_graph_replace_failed'));
        return result;
    };
    const connections = () => check(timeline.getTrackGraphConnections(track)).connections;
    const connect = ({busType, source, target}) =>
        check(timeline.connectTrackGraph(track, busType, source, target));
    const endKey = end => [end.type, end.nodeId || end.instanceId, end.busIndex];
    const edgeKey = edge => JSON.stringify([edge.busType, endKey(edge.source), endKey(edge.target)]);
    const touches = (end, id, node) => end.type === 'plugin'
        && (end.nodeId ? end.nodeId === node.nodeId : end.instanceId === id);
    function wait(read, done) {
        const deadline = Date.now() + 10000;
        for (let result = read(); ; result = read()) {
            if (done(result)) return result;
            if (Date.now() >= deadline) throw new Error(repl.text('signal_graph_replace_timeout'));
            __replCall('control.processEvents', {});
        }
    }
    function finish(job) {
        const result = wait(() => uapmd.mutations.getJob(job.jobId),
            result => result.state !== 'running' && result.state !== 'pending');
        uapmd.mutations.clearJob(job.jobId);
        if (result.state !== 'completed' || result.result?.success === false)
            throw new Error(result.error || result.result?.error || repl.text('signal_graph_replace_failed'));
    }
    function syncEdges(wanted) {
        const current = connections();
        const want = new Set(wanted.map(edgeKey));
        const have = new Set(current.map(edgeKey));
        for (const edge of current) {
            if (!want.has(edgeKey(edge)))
                check(timeline.disconnectTrackGraphConnection(track, edge.id));
        }
        for (const edge of wanted) {
            if (!have.has(edgeKey(edge))) connect(edge);
        }
    }
    function transfer(edge, next, current, destination) {
        const end = (port, output) => {
            if (!touches(port, instance, current)) return port;
            const bus = port.busIndex;
            const side = output ? 'outputs' : 'inputs';
            const eventSide = output ? 'eventOutput' : 'eventInput';
            const compatible = edge.busType === 'event'
                ? bus === 0 && destination[eventSide]
                : destination[side][bus] > 0
                    && (!current[side][bus] || current[side][bus] === destination[side][bus]);
            if (!compatible) {
                throw new Error(repl.text('signal_graph_replace_port', {
                    plugin:replacement.name, signal:edge.busType, direction:output ? 'out' : 'in', bus:String(bus),
                }));
            }
            return {...port, nodeId:destination.nodeId, instanceId:next};
        };
        return {...edge, source:end(edge.source, true), target:end(edge.target, false)};
    }

    const current = ports(instance);
    if (!current || current.busy || !track) throw new Error(repl.text('signal_graph_replace_failed'));
    const previousPatch = __replSignalPatches.get(instance);
    const before = timeline.getTrackGraphConnections(track);
    let next;
    check(sequencer.beginCompound('Replace plugin from Signal Flow'));
    try {
        if (!timeline.ensureDagGraph(track)) throw new Error(repl.text('signal_graph_replace_failed'));
        const original = connections();
        if (new Set(original.map(edgeKey)).size !== original.length)
            throw new Error(repl.text('signal_graph_replace_failed'));
        // Make the existing routes explicit before append can insert the new
        // plugin at the tail. The round trip only touches the clicked node.
        const incident = original.filter(edge =>
            touches(edge.source, instance, current) || touches(edge.target, instance, current));
        if (incident.length) {
            check(timeline.disconnectTrackGraphConnection(track, incident[0].id));
            connect(incident[0]);
        }
        next = uapmd.instancing.create(replacement.format, replacement.id, track);
        if (next < 0) throw new Error(repl.text('snippet_02'));
        // An automatically chained DAG may attach the new instance at the tail.
        // Remove those automatic connections and restore the original edges first.
        if (!incident.length) {
            const attached = new Set(connections().map(edgeKey));
            if (original.some(edge => !attached.has(edgeKey(edge))))
                throw new Error(repl.text('signal_graph_replace_failed'));
            syncEdges(original);
        }
        check(uapmd.instance(next).loadState(file));
        const destination = ports(next);
        if (!destination) throw new Error(repl.text('signal_graph_replace_failed'));
        const moved = incident.map(edge => transfer(edge, next, current, destination));
        const moveGroup = current.group !== destination.group;
        if (moveGroup && (current.group > 15 || destination.group > 15))
            throw new Error(repl.text('signal_graph_replace_failed'));
        if (current.bypassed !== destination.bypassed) {
            sequencer.setPluginBypassed(next, current.bypassed);
            if (ports(next)?.bypassed !== current.bypassed)
                throw new Error(repl.text('signal_graph_replace_failed'));
        }
        for (const edge of moved) connect(edge);
        uapmd.instance(instance).dispose();
        wait(pending, busy => !busy);
        if (ports(instance)) throw new Error(repl.text('signal_graph_replace_failed'));
        // Groups are unique within the track. The old group becomes available
        // only after removal, and the transfer is part of the same undo step.
        if (moveGroup && !__replCall('signalGraph.setGroup', {instanceId:next, group:current.group}))
            throw new Error(repl.text('signal_graph_replace_failed'));
        finish(sequencer.endCompound());
    } catch (error) {
        try {
            wait(pending, busy => !busy);
            finish(sequencer.cancelCompound());
            // Appending to an automatic DAG rewires its tail outside the undo
            // history. Cancellation can leave that one connection missing.
            if (before.success) syncEdges(before.connections);
            if (previousPatch && ports(instance)) __replSignalPatches.set(instance, previousPatch);
        } catch (rollback) {
            throw new Error(error.message + '\n' + repl.text('signal_graph_replace_rollback', {error:rollback.message}));
        }
        throw error;
    }
    plugins.rememberPatch(next, patch);
    if (repl.scope.target() === instance) repl.scope.setTarget(next);
    return next;
}
