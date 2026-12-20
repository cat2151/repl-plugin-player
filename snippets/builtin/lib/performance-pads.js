// A grid of instrument and drum pads beside an XY pad. The first pad plays at once, and the
// others join one by one while it plays. A pad that can't be made stays dark. Loading only
// defines functions.
(() => {
    const sequencer = uapmd.sequencer;
    const maker = include('builtin/lib/performance-pads-maker.js');
    const player = include('builtin/lib/performance-pads-player.js');
    const transport = include('builtin/lib/transport.js');

    function regions({width, height, xy, colors}) {
        const gap = Math.min(width, height) / 64;
        const half = width / 2;
        const side = (Math.min(half, height) - 5 * gap) / 4;
        const gridSize = 4 * side + 3 * gap;
        const left = half + (half - gridSize) / 2;
        const top = (height - gridSize) / 2;
        return [{rect:[gap, gap, half - 2 * gap, height - 2 * gap], color:xy.color, cursor:true},
            ...colors.map((color, i) => ({color,
                rect:[left + (i % 4) * (side + gap), top + Math.floor(i / 4) * (side + gap), side, side]}))];
    }

    // The files of sfz players are told apart by their folders, and often all named main.sfz.
    const inFolders = /\.(sfz|ariax)$/i;
    // Any other ending may belong to the name: Dexed has a CHOR.PIANO. A letter may follow,
    // as in .h2p:z.
    const extension = /\.(fxp|sfz|ariax|json|vstpreset|clap-preset|floe-preset|h2p|synthpatch|vvp|sxsnp|niner)(:\w)?$/i;

    // What names a pad, from its plugin down to its patch.
    function names({plugin, patch}) {
        const parts = patch.split(/[\\/]/);
        const file = parts.pop();
        const folders = inFolders.test(file) ? parts : [];
        if (folders.length && /^main\.sfz$/i.test(file)) return [plugin, ...folders];
        return [plugin, ...folders, file.replace(extension, '')];
    }

    // `first` is {format, plugin} of the first pad's instrument, and optionally its `patch`.
    // `last` lists the pluginIds slow to make: their pads come after all others.
    // `perPlugin`, `keyboard` and `phrase` are those of performance-pads-player.js.
    function open(options) {
        const {id, width, height, xy, drums, colors, first, last, perPlugin, keyboard, phrase, instrumentNote, instrumentChord} = options;
        const progression = cmrt_chord.note_progression(instrumentChord);
        if (progression.length !== 1) throw new Error('Expected one instrument chord: ' + instrumentChord);
        const [chordNotes] = progression;
        const drumNotes = [...drums.notes, drums.percussion[Math.floor(Math.random() * drums.percussion.length)]];
        if (colors.length !== 16 || drumNotes.length >= colors.length || drumNotes.some(note => !Number.isInteger(note)))
            throw new Error('Expected 16 pad colors and valid drum note mappings');
        const instrumentCount = colors.length - drumNotes.length;
        const trackIds = [];
        const instruments = maker.instruments(instrumentCount, {first, last}, trackIds);
        // The tracks of the pads this run replaces. Removing them takes longer than making the
        // first pad, so they go once that one plays.
        const replaced = globalThis.performancePadSession?.retire() ?? [];

        const scope = repl.scope.target();
        const pads = [];
        const instances = [];
        let gainEnabled = true;
        // The pads still to make, the kit's as one; unknown until the first one plays.
        let waiting;
        let making;
        let joining;
        let pressed;
        const playing = player.play({xy, pads, instrumentCount, instrumentNote, chordNotes, perPlugin, keyboard, phrase,
            select:pad => repl.ui.surface.setTitle(id, names(pad).join(' / '), pad.instance),
            sounded:pad => show(pads.indexOf(pad), [{pulse:true}]),
            loaded:pad => show(pads.indexOf(pad), [{label:names(pad)}])});
        function setGain(enabled) {
            repl.audio.setPadAutoGain(enabled ? instances : []);
            gainEnabled = enabled;
        }
        // Gives the region of pad i, and of those after it, the next of `looks`.
        function show(i, looks) {
            repl.ui.surface.update(id, Object.fromEntries(looks.map((look, n) => [i + n + 1, look])));
        }
        // Begins to make the next pad, which is pad i, or the kit's pads from i on.
        function makeNext() {
            const i = waiting.shift();
            making = i !== undefined && {i, ...(i < instrumentCount ? instruments.making(i)
                : maker.makingDrums(drums, drumNotes, trackIds))};
        }
        // The pads made, from pad i on, play from the next audio block on: a Note On in the
        // block that takes a patch is lost. The pads after the first were bypassed, and the
        // next block to end may have begun so.
        function join(i, made) {
            if (!made.length) return;
            instances.push(made[0].instance);
            if (gainEnabled) setGain(true);
            joining = {i, made, blocks:transport.blocks(), waits:i === 0 ? 1 : 2};
        }
        // One step of filling the grid; the surface is polled and drawn between two steps.
        function fill() {
            // Making a pad may drop the audio block it meets: let a note start first.
            if (pressed === transport.blocks()) return;
            if (joining) {
                const blocks = transport.blocks();
                if (blocks === joining.blocks) return;
                joining.blocks = blocks;
                if (--joining.waits > 0) return;
                const {i, made} = joining;
                joining = undefined;
                made.forEach((pad, n) => pads[i + n] = pad);
                show(i, made.map(pad => ({enabled:true, label:names(pad), image:pad.image})));
            } else if (replaced.length) maker.removeTrack(replaced.pop());
            else if (!waiting) {
                const {soon, late} = instruments.others();
                waiting = [...soon, instrumentCount, ...late];
                makeNext();
            } else if (making) {
                const made = making.step();
                if (!made) return;
                join(making.i, made);
                // Its files are read while the made one joins.
                makeNext();
            }
        }
        // Opens the plugin of the pad played last, or of the first one. Some plugins have no UI
        // to show, and the pads must outlive that.
        function showUI() {
            const pad = playing.lastPad() ?? pads[0];
            if (!pad) return;
            try { uapmd.instance(pad.instance).showUI(); }
            catch (error) { console.log(pad.plugin + ': ' + error.message); }
        }
        // Ends the session but for its tracks, which the caller takes over.
        function retire() {
            repl.tasks.cancel(id);
            repl.app.onExit(id, null);
            if (globalThis.performancePadSession === close) delete globalThis.performancePadSession;
            repl.ui.close(id);
            if (gainEnabled) setGain(false);
            playing.end();
            if (making) making.release();
            if (maker.instancesOn(trackIds).includes(repl.scope.target()))
                repl.scope.setTarget(scope < 0 || sequencer.getInstanceIds().includes(scope) ? scope : -1);
            return [...replaced.splice(0), ...trackIds.splice(0)];
        }
        function close() {
            for (const trackId of retire().reverse()) maker.removeTrack(trackId);
        }
        close.retire = retire;

        globalThis.performancePadSession = close;
        try {
            repl.ui.surface.show({id, width, height, regions:regions(options),
                header:{checkbox:'auto gain', checked:true, padGainMeter:true, button:'show UI'}});
            show(0, colors.map(() => ({enabled:false})));
            uapmd.audio.setEngineEnabled(true);
            join(0, instruments.makeFirst());
            repl.app.onExit(id, close);
            repl.tasks.every(id, 10, () => {
                try {
                    const frame = repl.ui.surface.poll(id);
                    if (!frame.open) { close(); return; }
                    if (frame.checked !== gainEnabled) setGain(frame.checked);
                    for (const event of frame.events) {
                        if (event.kind === 'button') { showUI(); continue; }
                        playing.input(event);
                        if (event.kind === 'down' || event.kind === 'keydown') pressed = transport.blocks();
                    }
                    playing.step();
                    fill();
                } catch (error) {
                    if (globalThis.performancePadSession === close) close();
                    throw error;
                }
            });
        } catch (error) {
            close();
            throw error;
        }
    }

    return {open};
})();
