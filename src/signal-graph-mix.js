({trackId, projectLoads, field}) => {
    if (repl.project.loads !== projectLoads ||
        !uapmd.sequencer.getTrackInfos().some(track => track.trackId === trackId)) return null;
    const mix = __replCall('timeline.trackMix', {trackId});
    return __replCall('timeline.trackMix', {trackId, [field]: !mix[field]});
}
