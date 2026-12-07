//! cat-smf-editor's Scenes: patterns laid out on the Scene's own lanes over its measures, and
//! sounded together as one loop. A Scene is taken whole from a request; nothing here edits one.
use crate::{Collection, Error, Rendered, MEASURE_TICKS};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Scene {
    pub id: u64,
    pub name: String,
    /// Its length in 4/4 measures.
    pub measures: u32,
    pub cells: Vec<SceneCell>,
}

impl Scene {
    pub fn length(&self) -> u64 {
        u64::from(self.measures) * MEASURE_TICKS
    }
}

/// One pattern placed in a Scene.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SceneCell {
    pub id: u64,
    /// The index of the Scene's lane.
    pub lane: usize,
    /// Zero-based measure of the Scene.
    pub measure: u32,
    pub pattern: u64,
    /// Commented out: kept, but not rendered.
    pub disabled: bool,
}

impl Collection {
    pub fn scene(&self, id: u64) -> Option<&Scene> {
        self.scenes.iter().find(|s| s.id == id)
    }

    /// A Scene of `cells`, whose ids are given here. Fails when a cell's pattern is unknown or
    /// it overlaps another cell on its lane.
    pub fn add_scene(
        &mut self,
        name: &str,
        measures: u32,
        cells: impl IntoIterator<Item = SceneCell>,
    ) -> Result<u64, Error> {
        let mut placed: Vec<SceneCell> = Vec::new();
        for cell in cells {
            let end = cell.measure + self.measures(cell.pattern)?;
            for other in placed.iter().filter(|o| o.lane == cell.lane) {
                let other_end = other.measure + self.measures(other.pattern)?;
                if cell.measure < other_end && end > other.measure {
                    return Err(Error::Overlap);
                }
            }
            placed.push(cell);
        }
        for cell in &mut placed {
            cell.id = self.take_id();
        }
        let id = self.take_id();
        self.scenes.push(Scene {
            id,
            name: name.to_owned(),
            measures,
            cells: placed,
        });
        Ok(id)
    }

    /// One clip per cell of the Scene not commented out, from the Scene's start.
    pub fn render_scene(&self, id: u64) -> Vec<Rendered> {
        let Some(scene) = self.scene(id) else {
            return Vec::new();
        };
        (scene.cells.iter())
            .filter(|cell| !cell.disabled)
            .filter_map(|cell| {
                let p = self.pattern(cell.pattern)?;
                Some(Rendered {
                    placement: cell.id,
                    pattern: p.id,
                    track_id: p.container.clone(),
                    start_tick: u64::from(cell.measure) * MEASURE_TICKS,
                    length_ticks: p.length(),
                    events: p.events.clone(),
                })
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cell(lane: usize, measure: u32, pattern: u64) -> SceneCell {
        SceneCell {
            id: 0,
            lane,
            measure,
            pattern,
            disabled: false,
        }
    }

    #[test]
    fn a_scene_renders_its_cells_from_its_start_but_the_commented_out() {
        let mut c = Collection::default();
        let first = c.create_pattern("t");
        let second = c.create_pattern("u");
        let off = SceneCell {
            disabled: true,
            ..cell(0, 1, first)
        };
        let cells = [cell(0, 0, first), cell(1, 1, second), off];
        let scene = c.add_scene("A", 2, cells).unwrap();
        let at: Vec<_> = (c.render_scene(scene).into_iter())
            .map(|r| (r.pattern, r.track_id, r.start_tick))
            .collect();
        let t = |s: &str| s.to_owned();
        assert_eq!(at, [(first, t("t"), 0), (second, t("u"), MEASURE_TICKS)]);
        assert_eq!(c.scene(scene).unwrap().length(), 2 * MEASURE_TICKS);
    }

    #[test]
    fn deleting_a_pattern_takes_its_cells_out() {
        let mut c = Collection::default();
        let first = c.create_pattern("t");
        let second = c.create_pattern("t");
        let scene = c
            .add_scene("A", 2, [cell(0, 0, first), cell(0, 1, second)])
            .unwrap();
        c.delete_pattern(first).unwrap();
        let left: Vec<u64> = c
            .scene(scene)
            .unwrap()
            .cells
            .iter()
            .map(|c| c.pattern)
            .collect();
        assert_eq!(left, [second]);
    }

    #[test]
    fn cells_overlapping_on_a_lane_or_of_no_pattern_fail() {
        let mut c = Collection::default();
        let first = c.create_pattern("t");
        let overlap = c.add_scene("A", 1, [cell(0, 0, first), cell(0, 0, first)]);
        assert_eq!(overlap, Err(Error::Overlap));
        assert_eq!(
            c.add_scene("A", 1, [cell(0, 0, first + 9)]),
            Err(Error::UnknownPattern)
        );
        assert!(c
            .add_scene("A", 1, [cell(0, 0, first), cell(1, 0, first)])
            .is_ok());
    }
}
