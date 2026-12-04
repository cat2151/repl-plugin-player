// Transport operations used by the headless mascot-pane regression.

// %% vocal clip
({filepath}) => {
    const vocalTrack = 1;
    const trackId = uapmd.sequencer.getTrackInfos()[vocalTrack].trackId;
    const rate = uapmd.sequencer.getSampleRate();
    __replCall('timeline.addAudioClip', {trackId, filepath, positionSamples:2 * rate});
}

// %% start
uapmd.timeline.setTempo(150);
uapmd.audio.setEngineEnabled(true);
uapmd.sequencer.startPlayback();

// %% seek
uapmd.sequencer.jumpPlayback(2);

// %% rest
uapmd.sequencer.jumpPlayback(2.65);

// %% muted vocal
{
    const vocalTrack = 1;
    const trackId = uapmd.sequencer.getTrackInfos()[vocalTrack].trackId;
    __replCall('timeline.trackMix', {trackId, muted:true});
    uapmd.sequencer.jumpPlayback(2);
}

// %% loop
{
    const vocalTrack = 1;
    const trackId = uapmd.sequencer.getTrackInfos()[vocalTrack].trackId;
    const rate = uapmd.sequencer.getSampleRate();
    __replCall('timeline.trackMix', {trackId, muted:false});
    repl.timeline.setLoop(2 * rate, 3 * rate);
    uapmd.sequencer.jumpPlayback(2.75);
}

// %% stop
uapmd.sequencer.stopPlayback();
