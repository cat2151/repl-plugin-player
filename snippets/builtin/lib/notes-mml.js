// Notes in ticks to and from a clip and MML. Loading only defines functions.
// A note is {tick, end, key, velocity (0..127)} in ticks of 480 per quarter, the MML's own.
(() => {
    const whole = 1920;
    const names = ['c', 'c+', 'd', 'd+', 'e', 'f', 'f+', 'g', 'g+', 'a', 'a+', 'b'];

    // The shortest token of every length that one token can write; the grammar has no tie. Of
    // equally short ones it is a plain one, from 1 to 64 with a dot at most.
    const tokens = new Map();
    function add(n, maxDots) {
        let part = Math.floor(whole / n), ticks = part;
        for (let dots = 0; dots <= maxDots; ++dots) {
            const token = n + '.'.repeat(dots);
            if (!tokens.has(ticks) || token.length < tokens.get(ticks).length) tokens.set(ticks, token);
            part = Math.floor(part / 2);
            ticks += part;
        }
    }
    for (let n = 1; n <= 64; n *= 2) add(n, 1);
    const plain = [...tokens.keys()];
    for (let n = 1; n <= whole; ++n) add(n, 3);
    const longestOf = lengths => {
        lengths.sort((a, b) => b - a);
        return ticks => lengths.find(length => length <= ticks);
    };
    const longest = longestOf([...tokens.keys()]), longestPlain = longestOf(plain);
    // Rests are split into plain lengths, unless what is left is off the sixty-fourths.
    const longestRest = ticks => ticks % 30 === 0 ? longestPlain(ticks) : longest(ticks);

    // The notes of uapmd.timeline.getClipUmpEvents(clipId), by tick then key.
    function read({events, tickResolution}) {
        const at = tick => Math.round(tick * 480 / tickResolution);
        const held = new Map(), notes = [];
        for (const {tick, words} of events) {
            const word = words[0] >>> 0, type = word >>> 28, status = (word >>> 20) & 15;
            if ((type !== 2 && type !== 4) || (status !== 8 && status !== 9)) continue;
            const key = (word >>> 8) & 127, id = ((word >>> 16) & 15) + '/' + key;
            const velocity = type === 2 ? word & 127 : words[1] >>> 25;
            if (status === 9 && velocity > 0) {
                const note = {tick:at(tick), end:at(tick), key, velocity};
                notes.push(note);
                if (!held.has(id)) held.set(id, []);
                held.get(id).push(note);
            } else {
                const note = held.get(id)?.shift();
                if (note) note.end = at(tick);
            }
        }
        return notes.sort((a, b) => a.tick - b.tick || a.key - b.key);
    }

    // The MML of `notes` followed by rests up to the tick `end`. `base` is the length written
    // once as `l<base>`; notes that overlap go to voices joined with ';'. A note too odd in
    // length for one token is written as the longest one that fits, then a rest. Of `tempos`
    // ([{tick, microseconds}] per quarter) a start at 120 is left out, and the changes after
    // the start are a voice of their own.
    function write({notes, end, tempos = [], base}) {
        const unit = whole / base;
        const token = ticks => ticks === unit ? '' : tokens.get(ticks);
        const rest = (voice, to) => {
            while (voice.at < to) {
                const ticks = longestRest(to - voice.at);
                voice.out.push('r' + token(ticks));
                voice.at += ticks;
            }
        };
        const level = velocity => Math.max(1, Math.min(15, Math.round(velocity * 15 / 127)));

        const chords = new Map();
        for (const {tick, end:until, key, velocity} of notes) {
            const id = [tick, until, velocity].join();
            if (!chords.has(id)) chords.set(id, {tick, until, level:level(velocity), keys:[]});
            chords.get(id).keys.push(key);
        }
        const voices = [];
        for (const {tick, until, level, keys} of chords.values()) {
            let voice = voices.find(v => v.at <= tick);
            if (!voice) voices.push(voice = {at:0, octave:null, level:15, out:[]});
            rest(voice, tick);
            const low = Math.floor(keys[0] / 12);
            if (voice.octave !== low) {
                const near = voice.octave !== null && Math.abs(low - voice.octave) === 1;
                voice.out.push(!near ? 'o' + low : low > voice.octave ? '<' : '>');
                voice.octave = low;
            }
            if (voice.level !== level) {
                voice.level = level;
                voice.out.push('v' + level);
            }
            const ticks = longest(Math.max(1, until - tick));
            let octave = low;
            const body = keys.map((key, i) => {
                const up = Math.floor(key / 12) - octave;
                octave += up;
                return '<'.repeat(up) + names[key % 12] + (i === 0 ? token(ticks) : '');
            }).join('');
            voice.out.push(keys.length > 1 ? `'${body}'` : body);
            voice.at = tick + ticks;
        }
        if (voices.length === 0) voices.push({at:0, out:[]});
        for (const voice of voices) rest(voice, end);
        const parts = voices.map(({out}) => {
            const head = /^o\d/.test(out[0] ?? '') ? out.splice(0, 1) : [];
            return [...head, 'l' + base, ...out];
        });

        const bpm = tempo => 't' + Math.round(6e7 / tempo.microseconds);
        const start = tempos.find(tempo => tempo.tick === 0);
        if (start && bpm(start) !== 't120') parts[0].unshift(bpm(start));
        const changes = tempos.filter(tempo => tempo.tick > 0);
        if (changes.length > 0) {
            const voice = {at:0, out:['l' + base]};
            for (const tempo of changes) {
                rest(voice, tempo.tick);
                voice.out.push(bpm(tempo));
            }
            parts.push(voice.out);
        }
        return parts.map(part => part.join(' ')).join(';');
    }

    return {read, write};
})();
