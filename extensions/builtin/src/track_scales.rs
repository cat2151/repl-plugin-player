use eframe::egui;
use pitches::TrackPitches;
use repl_extension_api::Frame;
use std::cmp::Reverse;

mod chords;
mod pitches;

const NOTES: [&str; 12] = [
    "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
];
const MAJOR: [&str; 12] = [
    "C", "Db", "D", "Eb", "E", "F", "F#", "G", "Ab", "A", "Bb", "B",
];
const MINOR: [&str; 12] = [
    "C", "C#", "D", "Eb", "E", "F", "F#", "G", "G#", "A", "Bb", "B",
];
const STEPS: [[usize; 7]; 2] = [[0, 2, 4, 5, 7, 9, 11], [0, 2, 3, 5, 7, 8, 10]];

#[derive(Clone, Copy, PartialEq, Eq)]
struct Scale {
    root: usize,
    minor: bool,
}

impl Scale {
    fn label(self) -> String {
        if self.minor {
            format!("{} minor", MINOR[self.root])
        } else {
            format!("{} major", MAJOR[self.root])
        }
    }

    fn matching(self, counts: &[usize; 12]) -> usize {
        STEPS[usize::from(self.minor)]
            .iter()
            .map(|step| counts[(self.root + step) % 12])
            .sum()
    }
}

#[derive(Clone, Copy)]
struct Candidate {
    scale: Scale,
    matching: usize,
    bass_root_count: usize,
}

impl Candidate {
    fn score(self) -> (usize, usize) {
        // Tonic evidence breaks ties between candidates with the same note coverage.
        (self.matching, self.bass_root_count)
    }
}

#[derive(Default)]
struct TrackEvidence {
    counts: [usize; 12],
    mode: Option<(usize, usize)>,
    total: usize,
}

impl From<&TrackPitches<'_>> for TrackEvidence {
    fn from(track: &TrackPitches) -> Self {
        let mut evidence = Self::default();
        for (note, &count) in track
            .melodic
            .iter()
            .enumerate()
            .filter(|&(_, &count)| count > 0)
        {
            evidence.counts[note % 12] += count;
            evidence.total += count;
            if evidence.mode.is_none_or(|(_, best)| count > best) {
                evidence.mode = Some((note, count));
            }
        }
        evidence
    }
}

fn ranked(candidates: impl IntoIterator<Item = Candidate>) -> Vec<Candidate> {
    let mut candidates: Vec<_> = candidates
        .into_iter()
        .filter(|candidate| candidate.matching > 0)
        .collect();
    candidates.sort_by_key(|candidate| Reverse(candidate.score()));
    candidates
}

fn sole_leader(candidates: &[Candidate]) -> Option<Candidate> {
    let first = *candidates.first()?;
    candidates
        .get(1)
        .is_none_or(|second| first.score() > second.score())
        .then_some(first)
}

struct Analysis {
    tracks: Vec<TrackEvidence>,
    bass: Option<usize>,
    local: Vec<Vec<Candidate>>,
    project: Vec<Candidate>,
}

impl Analysis {
    fn infer(tracks: &[TrackPitches]) -> Self {
        let tracks: Vec<_> = tracks.iter().map(TrackEvidence::from).collect();
        // For equal modal pitches favor the track with more occurrences of that pitch.
        let bass = tracks
            .iter()
            .enumerate()
            .filter_map(|(index, track)| track.mode.map(|(note, count)| (index, note, count)))
            .min_by_key(|&(_, note, count)| (note, Reverse(count)))
            .map(|(index, _, _)| index);
        let root_counts = bass.map_or([0; 12], |index| tracks[index].counts);
        let scales = (0..12).flat_map(|root| [false, true].map(move |minor| Scale { root, minor }));
        let mut local = vec![Vec::new(); tracks.len()];
        let mut project = Vec::new();
        for scale in scales {
            let bass_root_count = root_counts[scale.root];
            let mut matching = 0;
            for (track, candidates) in tracks.iter().zip(&mut local) {
                let count = scale.matching(&track.counts);
                candidates.push(Candidate {
                    scale,
                    matching: count,
                    bass_root_count,
                });
                // Project coverage counts each melodic note once, independent of its track.
                matching += count;
            }
            project.push(Candidate {
                scale,
                matching,
                bass_root_count,
            });
        }
        Self {
            tracks,
            bass,
            local: local.into_iter().map(ranked).collect(),
            project: ranked(project),
        }
    }

    fn project_keys(&self) -> String {
        let best = self.project[0].score();
        let mut roots = [false; 12];
        for candidate in self.project.iter().take_while(|item| item.score() == best) {
            roots[candidate.scale.root] = true;
        }
        NOTES
            .into_iter()
            .zip(roots)
            .filter_map(|(note, present)| present.then_some(note))
            .collect::<Vec<_>>()
            .join(" / ")
    }
}

fn scale_label(ui: &mut egui::Ui, scale: Scale, highlight: bool) -> egui::Response {
    if highlight {
        ui.colored_label(
            ui.visuals().hyperlink_color,
            egui::RichText::new(scale.label()).strong(),
        )
    } else {
        ui.label(scale.label())
    }
}

fn fit(ui: &mut egui::Ui, candidate: Candidate, total: usize) {
    let percent = candidate.matching as f64 * 100.0 / total as f64;
    ui.label(format!("{percent:.1}%"));
    ui.label(format!("{}/{total}", candidate.matching));
}

fn show_row(
    ui: &mut egui::Ui,
    frame: &Frame,
    tracks: &[TrackPitches],
    analysis: &Analysis,
    index: usize,
) {
    let track = &tracks[index];
    let evidence = &analysis.tracks[index];
    let is_bass = analysis.bass == Some(index);
    let is_drum = evidence.total == 0 && track.percussion.iter().any(|&count| count > 0);
    let local = &analysis.local[index];
    let project = sole_leader(&analysis.project);
    let project_rank = project.and_then(|winner| {
        local
            .iter()
            .position(|candidate| candidate.scale == winner.scale)
    });
    let top = local.get(project_rank.unwrap_or(0)).copied();
    let highlight = top.is_some_and(|candidate| {
        candidate.matching == evidence.total
            && (project_rank.is_some()
                || sole_leader(local).is_some_and(|leader| leader.scale == candidate.scale))
    });
    let row = ui.allocate_ui_with_layout(
        egui::vec2(ui.available_width(), 0.0),
        egui::Layout::left_to_right(egui::Align::Center).with_main_wrap(true),
        |ui| {
            if is_bass {
                ui.strong(format!("{} (Bass)", track.label));
            } else {
                ui.strong(track.label);
            }
            if let Some(candidate) = top {
                scale_label(ui, candidate.scale, highlight);
                if let Some(chord) = chords::matching(candidate.scale, track.active_classes) {
                    ui.label(chord);
                }
            } else {
                ui.label(if is_drum { "-" } else { "—" });
            }
        },
    );
    if evidence.total > 0 || is_drum {
        row.response.on_hover_ui_at_pointer(|ui| {
            let counts = if is_drum {
                &track.percussion
            } else {
                &evidence.counts
            };
            let pitches = NOTES
                .iter()
                .zip(counts)
                .filter_map(|(&name, &count)| (count > 0).then_some(name))
                .collect::<Vec<_>>()
                .join(" ");
            ui.monospace(format!("notes: {pitches}"));
            let ja = frame.language == "ja";
            if is_drum {
                ui.label(if ja {
                    "Drum（Ch.10から推定）"
                } else {
                    "Drum (inferred from Ch.10)"
                });
                return;
            }
            if is_bass {
                ui.label(if ja {
                    "Bass（最低音から推定）"
                } else {
                    "Bass (inferred from lowest note)"
                });
                let keys = analysis.project_keys();
                ui.label(if ja {
                    format!("Key={keys}（notesから推定）")
                } else {
                    format!("Key={keys} (inferred from notes)")
                });
            }
            egui::Grid::new("candidates").show(ui, |ui| {
                for rank in project_rank
                    .into_iter()
                    .chain((0..local.len()).filter(|rank| Some(*rank) != project_rank))
                {
                    let candidate = local[rank];
                    scale_label(
                        ui,
                        candidate.scale,
                        highlight && top.is_some_and(|top| top.scale == candidate.scale),
                    );
                    fit(ui, candidate, evidence.total);
                    ui.end_row();
                }
            });
        });
    }
}

fn show_project(ui: &mut egui::Ui, frame: &Frame, tracks: &[TrackPitches], analysis: &Analysis) {
    let ja = frame.language == "ja";
    let total = analysis.tracks.iter().map(|track| track.total).sum();
    let leader = sole_leader(&analysis.project);
    let row = ui.allocate_ui_with_layout(
        egui::vec2(ui.available_width(), 0.0),
        egui::Layout::left_to_right(egui::Align::Center).with_main_wrap(true),
        |ui| {
            ui.strong(if ja {
                "全トラック"
            } else {
                "Project scales"
            });
            if let Some(candidate) = leader {
                scale_label(ui, candidate.scale, true);
                if let Some(chord) = chords::project(candidate.scale, tracks, analysis.bass) {
                    ui.label(chord);
                }
            } else {
                ui.label("—");
            }
        },
    );
    row.response.on_hover_ui_at_pointer(|ui| {
        let keys = analysis.project_keys();
        ui.label(if ja {
            format!("Key={keys}（Bassより）")
        } else {
            format!("Key={keys} (from Bass)")
        });
        egui::Grid::new("project-candidates").show(ui, |ui| {
            ui.label(if ja { "スケール" } else { "Scale" });
            ui.label(if ja { "一致率" } else { "Fit" });
            ui.label(if ja { "一致音数" } else { "Notes" });
            ui.label(if ja {
                "ベースの主音数"
            } else {
                "Tonic in bass"
            });
            ui.end_row();
            for &candidate in &analysis.project {
                scale_label(
                    ui,
                    candidate.scale,
                    leader.is_some_and(|first| first.scale == candidate.scale),
                );
                fit(ui, candidate, total);
                ui.label(candidate.bass_root_count.to_string());
                ui.end_row();
            }
        });
    });
}

pub fn show(ui: &mut egui::Ui, frame: &Frame) {
    let tracks = frame.tracks.as_ref().map_or_else(Vec::new, pitches::count);
    let analysis = Analysis::infer(&tracks);
    egui::ScrollArea::vertical().show(ui, |ui| {
        if !analysis.project.is_empty() {
            show_project(ui, frame, &tracks, &analysis);
            ui.separator();
        }
        for index in 0..tracks.len() {
            if index > 0 {
                ui.separator();
            }
            ui.push_id(index, |ui| show_row(ui, frame, &tracks, &analysis, index));
        }
    });
}
