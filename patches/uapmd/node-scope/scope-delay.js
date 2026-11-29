// %% prepare comparison
{
    const track = 0;
    const patch = include('builtin/lib/patch.js');
    const effect = include('builtin/lib/effect.js');
    const preset = 'Delay/Rhythmic 1.srgfx';
    patch.use({track, format:'CLAP', plugin:'Surge XT', patch:'patches_factory/Templates/Init Saw.fxp'});
    const delay = effect.use({track, format:'CLAP', plugin:'Surge XT Effects', preset, value:preset});
    const info = uapmd.sequencer.getTrackInfos()[track];
    const node = info.nodes.find(node => node.instanceId === delay.instanceId);
    const endpoint = {trackId:info.trackId, nodeId:node.nodeId, bus:0};
    repl.ui.openExtension('builtin/scope', 'before', {...endpoint, direction:'input'});
    repl.ui.openExtension('builtin/scope', 'after', {...endpoint, direction:'output'});
    ({...endpoint, instance:delay.instanceId});
}

// %% start note
{
    const track = 0;
    repl.scope.setTarget(-1);
    uapmd.audio.setEngineEnabled(true);
    const instrument = include('builtin/lib/plugins.js').instrumentOn(track);
    uapmd.sequencer.sendNoteOn(instrument, 60, 40);
}

// %% bypass
({instance}) => uapmd.sequencer.setPluginBypassed(instance, true)

// %% select pitched plugin outputs
{
    const trackIndex = 0;
    const info = uapmd.sequencer.getTrackInfos()[trackIndex];
    const instrument = include('builtin/lib/plugins.js').instrumentOn(trackIndex);
    const synthNode = info.nodes.find(node => node.instanceId === instrument);
    const delayNode = info.nodes.find(node => node.displayName === 'Surge XT Effects');
    const endpoint = {trackId:info.trackId, direction:'output', bus:0, midiNodeId:synthNode.nodeId};
    repl.ui.openExtension('builtin/scope', 'before', {...endpoint, nodeId:synthNode.nodeId});
    repl.ui.openExtension('builtin/scope', 'after', {...endpoint, nodeId:delayNode.nodeId});
    synthNode.nodeId;
}

// %% change pitch
({previous, next}) => {
    const track = 0;
    const instrument = include('builtin/lib/plugins.js').instrumentOn(track);
    uapmd.sequencer.sendNoteOff(instrument, previous);
    uapmd.sequencer.sendNoteOn(instrument, next, 40);
}

// %% play MIDI clip
({previous, pitch}) => {
    const track = 0;
    const instrument = include('builtin/lib/plugins.js').instrumentOn(track);
    uapmd.sequencer.sendNoteOff(instrument, previous);
    include('builtin/lib/midi.js').addNoteClip(track,
        {bpm:120, pitch, velocity:30000, start:0, length:16});
    uapmd.sequencer.startPlayback();
}
