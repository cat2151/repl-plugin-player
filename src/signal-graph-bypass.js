({instanceId, projectLoads}) => {
    if (repl.project.loads !== projectLoads) return;
    const node = __replCall('signalGraph.nodePorts', {instanceId});
    if (!node || node.busy) return;
    uapmd.sequencer.setPluginBypassed(instanceId, !node.bypassed);
}
