//! `audio.slice`: a WAV buffer cut at the Note On times of an SMF buffer.
use super::{Store, wav};
use midly::{MetaMessage, MidiMessage, Smf, Timing, TrackEventKind};

/// The sample positions at `rate` of every Note On (velocity above 0) in the SMF,
/// sorted, a chord's notes counted once. Tempo changes on any track apply.
pub(crate) fn note_on_samples(smf: &[u8], rate: u32) -> Result<Vec<u64>, String> {
    let smf = Smf::parse(smf).map_err(|e| e.to_string())?;
    let Timing::Metrical(division) = smf.header.timing else {
        return Err("SMF with timecode timing is not supported".into());
    };
    let division = f64::from(u16::from(division));
    let mut tempos = Vec::new();
    let mut notes = Vec::new();
    for track in &smf.tracks {
        let mut tick = 0_u64;
        for event in track {
            tick += u64::from(u32::from(event.delta));
            match event.kind {
                TrackEventKind::Meta(MetaMessage::Tempo(t)) => tempos.push((tick, u32::from(t))),
                TrackEventKind::Midi {
                    message: MidiMessage::NoteOn { vel, .. },
                    ..
                } if u8::from(vel) > 0 => notes.push(tick),
                _ => {}
            }
        }
    }
    tempos.sort_by_key(|&(tick, _)| tick);
    // Seconds at `tick`, at 500000 microseconds per beat until the first tempo event.
    let seconds = |tick: u64| {
        let (mut at, mut tempo, mut total) = (0_u64, 500_000_f64, 0.0);
        for &(change, next) in tempos.iter().take_while(|&&(change, _)| change <= tick) {
            total += (change - at) as f64 / division * tempo / 1e6;
            (at, tempo) = (change, f64::from(next));
        }
        total + (tick - at) as f64 / division * tempo / 1e6
    };
    let mut samples: Vec<u64> = notes
        .into_iter()
        .map(|tick| (seconds(tick) * f64::from(rate)).round() as u64)
        .collect();
    samples.sort_unstable();
    samples.dedup();
    Ok(samples)
}

/// `<prefix>NN.wav`: a slice from each Note On to the next (the last to the end of
/// the WAV). Slices left from an earlier, longer cut are removed, files included.
pub(crate) fn run(
    store: &mut Store,
    wav: &str,
    midi: &str,
    prefix: &str,
) -> Result<Vec<String>, String> {
    let audio = wav::decode(&store.get(wav)?)?;
    let frames = audio.frames() as u64;
    let starts: Vec<usize> = note_on_samples(&store.get(midi)?, audio.rate)?
        .into_iter()
        .filter(|&s| s < frames)
        .map(|s| s as usize)
        .collect();
    if starts.is_empty() {
        return Err(format!("{midi} has no Note On within {wav}"));
    }
    let name = |index: usize| format!("{prefix}{index:02}.wav");
    let mut names = Vec::new();
    for (index, &start) in starts.iter().enumerate() {
        let end = starts.get(index + 1).copied().unwrap_or(audio.frames());
        names.push(name(index));
        store.put(&name(index), wav::encode(&audio, start, end)?)?;
    }
    let stale = |file: &str| {
        let digits = file.strip_prefix(prefix)?.strip_suffix(".wav")?;
        let index: usize = digits
            .parse()
            .ok()
            .filter(|_| digits.bytes().all(|b| b.is_ascii_digit()))?;
        (index >= starts.len()).then(|| file.to_owned())
    };
    let mut leftovers: Vec<String> = store.files()?.iter().filter_map(|f| stale(f)).collect();
    leftovers.extend(store.names().filter_map(|(n, _)| stale(n)));
    leftovers.iter().try_for_each(|file| store.remove(file))?;
    Ok(names)
}
