({trackIndex, notes, on}) => {
    const instrument = include('builtin/lib/plugins.js').instrumentOn(trackIndex);
    if (instrument < 0) return null;
    for (const {group, channel, note, velocity} of notes)
        repl.midi.note({instanceId: instrument, group, channel, note, velocity: on ? velocity : 0, on});
    return instrument;
}
