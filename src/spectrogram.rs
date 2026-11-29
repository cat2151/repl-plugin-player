//! The last spectra of an input, one column per spectrum tick of the scope worker.
use crate::spectrum;
use std::{collections::VecDeque, sync::Arc};

/// Columns kept: 5 s at the worker's column tick.
pub const COLUMNS: usize = 300;

/// Oldest first, always `COLUMNS` long. `None` is a tick without a full fresh window.
pub struct Display {
    pub columns: Vec<Option<Arc<spectrum::Display>>>,
    /// How many columns have been pushed; the last of `columns` is this one.
    pub newest: u64,
    pub sample_rate: u32,
}

pub struct History {
    columns: VecDeque<Option<Arc<spectrum::Display>>>,
    pushed: u64,
    sample_rate: u32,
}

impl History {
    pub fn new(sample_rate: u32) -> Self {
        Self {
            columns: std::iter::repeat_with(|| None).take(COLUMNS).collect(),
            pushed: 0,
            sample_rate,
        }
    }

    pub fn push(&mut self, column: Option<Arc<spectrum::Display>>) -> Display {
        self.columns.pop_front();
        self.columns.push_back(column);
        self.pushed += 1;
        Display {
            columns: self.columns.iter().cloned().collect(),
            newest: self.pushed,
            sample_rate: self.sample_rate,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn newest_column_is_last_and_length_stays_fixed() {
        let mut history = History::new(48_000);
        let column = Arc::new(spectrum::Display {
            bins: vec![[0.0; 2]; 3],
            sample_rate: 48_000,
        });
        let display = history.push(Some(Arc::clone(&column)));
        assert_eq!(display.columns.len(), COLUMNS);
        assert_eq!(display.newest, 1);
        assert!(display.columns[..COLUMNS - 1].iter().all(Option::is_none));
        let display = history.push(None);
        assert_eq!(display.columns.len(), COLUMNS);
        assert_eq!(display.newest, 2);
        assert!(Arc::ptr_eq(
            display.columns[COLUMNS - 2].as_ref().unwrap(),
            &column
        ));
        assert!(display.columns[COLUMNS - 1].is_none());
    }
}
