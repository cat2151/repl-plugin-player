use repl_extension_api::signal_graph::{Edge, Endpoint, Track};
use std::collections::{BTreeMap, BTreeSet};

pub fn node(id: &str) -> Endpoint {
    Endpoint::Node { id: id.into() }
}

/// Longest path through the lane, keeping unconnected nodes visible.
pub fn columns(track: &Track, edges: &[Edge]) -> BTreeMap<Endpoint, usize> {
    let mut columns: BTreeMap<_, _> = track.nodes.iter().map(|info| (node(&info.id), 1)).collect();
    let mut incoming: BTreeMap<_, usize> = columns.keys().map(|key| (key.clone(), 0)).collect();
    let mut successors: BTreeMap<_, BTreeSet<_>> = BTreeMap::new();
    for edge in edges {
        if columns.contains_key(&edge.source.node)
            && columns.contains_key(&edge.target.node)
            && successors
                .entry(&edge.source.node)
                .or_default()
                .insert(&edge.target.node)
        {
            *incoming.get_mut(&edge.target.node).unwrap() += 1;
        }
    }
    let mut ready: Vec<_> = incoming
        .iter()
        .filter(|(_, count)| **count == 0)
        .map(|(key, _)| key.clone())
        .collect();
    while let Some(key) = ready.pop() {
        let next = columns[&key] + 1;
        if let Some(targets) = successors.get(&key) {
            for &target in targets {
                let rank = columns.get_mut(target).unwrap();
                *rank = (*rank).max(next);
                let count = incoming.get_mut(target).unwrap();
                *count -= 1;
                if *count == 0 {
                    ready.push(target.clone());
                }
            }
        }
    }
    columns
}
