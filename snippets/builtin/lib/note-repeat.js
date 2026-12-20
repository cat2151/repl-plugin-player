// Repeats steps of notes in time on the audio clock. Loading only defines functions.
(() => {
    const plugins = include('builtin/lib/plugins.js');
    const velocity = 0xF800; // That of uapmd.sequencer.sendNoteOn.
    const maxQueued = 4; // The plans repl.sequence holds until its next step takes them.

    // The sequence of one track plays beside an evolving loop, which repl.sequence.clear() stops
    // and whose pending plans are not ours.
    const call = (name, args = {}) => __replCall('sequence.' + name, args);

    // One repetition at a time. start() ends the sequence a script has set.
    function create() {
        let playing, queued, unsent, count;
        function send() {
            if (!call('pending', {besideEvolve:true})) queued = 0;
            unsent = queued === maxQueued;
            if (unsent) return;
            // The number of a track changes when one before it is removed.
            const {instance, ...plan} = playing;
            call('set', {...plan, track:plugins.trackFor(instance), velocity, free:true});
            ++queued;
        }
        return {
            // `steps` lists the notes of each step, and a rest as [].
            start(instance, steps, {bpm, beats, gate}) {
                if (globalThis.evolveLoop) call('clear');
                else repl.sequence.clear();
                playing = {instance, steps, bpm, beats, gate};
                queued = 0;
                count = 0;
                send();
            },
            // Other `steps` from the next step on, or another `instance`, which ends the notes
            // of the one before at once. There are as many steps as before.
            change(changes) {
                Object.assign(playing, changes);
                send();
            },
            // To be called now and then from start() to stop(), for a change that found the
            // queue full. Returns how many steps began since the last call.
            step() {
                if (unsent) send();
                const before = count;
                count = repl.sequence.steps();
                return count - before;
            },
            stop() {
                unsent = false;
                call('clear');
            }
        };
    }

    return {create};
})();
