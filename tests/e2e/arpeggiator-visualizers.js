// `arpeggiator-visualizers`: while the built-in `try-arpeggiator`, and then its realtime one,
// plays, Note Flow, Oscilloscope and Spectrum panes opened on its track show its notes and
// sound. The run
// is Rust (`src/gui/arpeggiator/arpeggiator_visualizer_regression.rs`); it calls these function
// cells by title. The snippet's track, plugin and settings are not expected values.

// %% open visualizers
// Returns the scope input and the pitches of the arpeggio's notes.
() => {
    const state = globalThis.arpeggiator;
    e2e.assert(state, 'The snippet started no arpeggiator');
    const info = uapmd.sequencer.getTrackInfos()[state.track];
    const instance = include('builtin/lib/plugins.js').instrumentOn(state.track);
    const node = info.nodes.find(node => node.instanceId === instance);
    e2e.assert(node, `No node of instrument ${instance}`);
    const output = {trackId:info.trackId, nodeId:node.nodeId, direction:'output', bus:0};
    repl.ui.openExtension('builtin/note-flow', 'arp', {trackId:info.trackId});
    repl.ui.openExtension('builtin/scope', 'arp', {...output, midiNodeId:node.nodeId});
    // Without a MIDI source, so the scope's pitch is read only from the scope's own input.
    repl.ui.openExtension('builtin/spectrum', 'arp', output);
    // The realtime arpeggio has no clip, but the notes it loops.
    let pitches = repl.arpeggio.view?.notes.map(({pitch}) => pitch);
    if (state.clipId) {
        const clip = e2e.clips(state.track).find(clip => clip.clipId === state.clipId());
        e2e.assert(clip, 'The arpeggio clip is not on its track');
        pitches = clip.midi.events.filter(({words:[word]}) => (word >>> 20 & 15) === 9)
            .map(({words:[word]}) => word >>> 8 & 127);
    }
    e2e.assert(pitches, 'No notes of the arpeggio');
    return {trackId:info.trackId, nodeId:node.nodeId,
        pitches:[...new Set(pitches)].sort((a, b) => a - b)};
}

// %% close
() => {
    e2e.assert(globalThis.arpeggiator, 'The arpeggiator stopped before close');
    globalThis.arpeggiator.close();
    e2e.assert(e2e.waitFor(() => repl.test.notes().length === 0, 1000), 'Notes left held');
    return 'closed';
}
