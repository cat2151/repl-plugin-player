//! No note of the drums is cut where the disk could not keep up with the render: each buffer
//! taken is the sound of the kit's samples read whole, made with no other instance of it
//! alive. Taken in the user's order (the result loops, then the row without the effects), twice
//! in a row, with the Step Sequencer's track beside it, after an edit, with another kit and
//! without effects. The samples are read once for all of them until another kit is picked, by
//! one instance off the tracks. A kit that never sounds twice the same is only logged.
use super::{
    Wav, browse, call, cell, dry,
    rerun::run_cell,
    while_making::{errors, place, wait_made},
    write_back,
};
use crate::e2e_script::Script;
use crate::gui::dock::{
    e2e_engine::{control, listen},
    harness::Harness,
};
use serde_json::{Value, json};
use std::{
    sync::Arc,
    time::{Duration, Instant},
};

/// A test-owned `mml:` typed over the cell's: a crash and rides of General MIDI left to ring.
const TYPED: &str =
    "'o3 l16 c r <c+ r r r d+ r >d r <d+ r d+ r >c r c r r r d r r r <d+ r r r >d r r r'";
/// How far below the reference a difference is for the two to be the same sound.
const SAME_DB: f64 = -60.0;

struct Take {
    what: &'static str,
    row: &'static str,
    wav: Arc<Vec<u8>>,
    /// What the cell `take the kit` tells.
    kit: Value,
}

#[derive(Default)]
pub(super) struct Takes {
    takes: Vec<Take>,
    /// What each take is beside its reference, as far as they are compared.
    compared: Vec<Value>,
}

/// Before the snippet is picked.
pub(super) fn watch(harness: &mut Harness, script: &Script) -> Result<Takes, String> {
    cell(harness, script, "watch the kits")?;
    Ok(Takes::default())
}

impl Takes {
    /// Keeps the buffer `row` as it is now.
    pub(super) fn take(
        &mut self,
        harness: &mut Harness,
        script: &Script,
        what: &'static str,
        row: &'static str,
    ) -> Result<(), String> {
        let kit = call(harness, script, "take the kit", &json!({"output": row}))?;
        let wav = browse::buffer(row)?.ok_or(format!("No {row} to take: {what}"))?;
        self.takes.push(Take {
            what,
            row,
            wav,
            kit,
        });
        Ok(())
    }

    fn take_dry(
        &mut self,
        harness: &mut Harness,
        script: &Script,
        what: &'static str,
    ) -> Result<(), String> {
        dry::make(harness)?;
        self.take(harness, script, what, dry::DRY)
    }

    /// With the result looping and nothing else done.
    pub(super) fn first(&mut self, harness: &mut Harness, script: &Script) -> Result<(), String> {
        self.take_dry(harness, script, "first")?;
        // The preview stopped the loop, and goes on without its buffer.
        cell(harness, script, "loop again")?;
        control(harness)?.eval(
            &format!("repl.buffers.remove('{}')", dry::DRY),
            "made anew at the next click",
        )?;
        self.take_dry(harness, script, "again")?;
        // Now, as a pattern placed later may have another tempo within the length of these.
        cell(harness, script, "release the kit held")?;
        self.compare(harness, script)?;
        cell(harness, script, "loop again").map(drop)
    }

    /// With the Step Sequencer's track: another phrase, and a step placed in it.
    pub(super) fn edited(&mut self, harness: &mut Harness, script: &Script) -> Result<(), String> {
        let before = write_back::literal(harness)?;
        harness.editor.code = harness.editor.code.replace(&before, TYPED);
        run_cell(harness, script)?;
        self.take_dry(harness, script, "typed")?;
        place(harness, script)?;
        wait_made(harness, script)?;
        self.take_dry(harness, script, "edited")
    }

    /// Compares the takes not compared yet. Only a sforzando reading for itself tells how the
    /// samples sound whole, so none is to be alive.
    fn compare(&mut self, harness: &mut Harness, script: &Script) -> Result<(), String> {
        for index in self.compared.len()..self.takes.len() {
            let whole = reference(harness, script, index)?;
            let again = reference(harness, script, index)?;
            let take = &self.takes[index];
            let (_, taken) = Wav::samples(&take.wav)?;
            self.compared
                .push(json!({"what": take.what, "row": take.row, "kit": take.kit,
                "steady_db": difference_db(&again, &whole),
                "difference_db": difference_db(&taken, &whole)}));
        }
        Ok(())
    }

    pub(super) fn check(&mut self, harness: &mut Harness, script: &Script) -> Result<(), String> {
        let errors_before = errors(harness)?.len();
        let held = cell(harness, script, "instances off the tracks")?;
        cell(harness, script, "leave no instance")?;
        until(harness, "The instances are gone", |harness| {
            Ok(cell(harness, script, "instances")?.as_f64() == Some(0.0))
        })?;
        self.compare(harness, script)?;
        let errors = errors(harness)?.split_off(errors_before);
        let compared = &self.compared;
        let case = json!({"held": held, "compared": compared, "errors": errors});
        control(harness)?
            .log
            .event("amen_break_whole", case.clone())?;
        let db = |c: &Value, key: &str| c[key].as_f64().unwrap_or_default();
        let steady: Vec<_> = (compared.iter())
            .filter(|c| db(c, "steady_db") <= SAME_DB)
            .collect();
        // The Step Sequencer's track is there from the edits on.
        let streams = |c: &Value| {
            let on_tracks = c["kit"]["onTracks"].as_array().cloned().unwrap_or_default();
            let beside = !["first", "again"].contains(&c["what"].as_str().unwrap_or_default());
            on_tracks.is_empty() == beside
                || c["kit"]["streaming"] != "0"
                || on_tracks.iter().any(|streaming| streaming != "0")
        };
        // One picked is the second kit read.
        let reads = |c: &Value| match c["what"].as_str() {
            Some("another kit" | "no effects") => 2.0,
            _ => 1.0,
        };
        if steady.is_empty()
            || steady.iter().any(|c| db(c, "difference_db") > SAME_DB)
            || compared.iter().any(streams)
            || (compared.iter()).any(|c| c["kit"]["reads"].as_f64() != Some(reads(c)))
            || held.as_f64() != Some(1.0)
            || !errors.is_empty()
        {
            return Err(format!("The drums and the kit read whole: {case}"));
        }
        Ok(())
    }
}

fn until(
    harness: &mut Harness,
    what: &str,
    mut done: impl FnMut(&mut Harness) -> Result<bool, String>,
) -> Result<(), String> {
    let deadline = Instant::now() + Duration::from_secs(60);
    while !done(harness)? {
        if Instant::now() >= deadline {
            return Err(format!("{what}: not within 60 s"));
        }
        listen(harness, 20)?;
    }
    Ok(())
}

/// The samples of the take `index` rendered with the kit read whole by an instance of its own.
fn reference(harness: &mut Harness, script: &Script, index: usize) -> Result<Vec<f32>, String> {
    call(harness, script, "reference", &json!({"index": index}))?;
    until(harness, "The reference", |harness| {
        let job = cell(harness, script, "reference made")?;
        match job["state"].as_str() {
            Some("running") => Ok(false),
            Some("completed") => Ok(true),
            _ => Err(format!("The reference of take {index}: {job}")),
        }
    })?;
    let wav = browse::buffer("e2e-whole.wav")?.ok_or("No reference")?;
    cell(harness, script, "drop the reference")?;
    Ok(Wav::samples(&wav)?.1)
}

/// How loud the difference of the two is, in dB of `whole`.
fn difference_db(wav: &[f32], whole: &[f32]) -> f64 {
    if wav.len() != whole.len() {
        return 0.0;
    }
    let power = |values: &mut dyn Iterator<Item = f64>| values.map(|v| v * v).sum::<f64>();
    let own = power(&mut whole.iter().map(|v| f64::from(*v)));
    let difference = power(&mut (wav.iter().zip(whole)).map(|(a, b)| f64::from(a - b)));
    10.0 * (difference / own + 1e-30).log10()
}
