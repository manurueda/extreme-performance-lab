//! What bookings are for.

use crate::Booking;

pub fn twins<M>(bookings: &[Booking<M>]) -> Vec<Vec<usize>> {
    let mut groups: Vec<Vec<usize>> = Vec::new();
    for (at, one) in bookings.iter().enumerate() {
        match groups.iter_mut().find(|group| plain(&bookings[group[0]].label) == plain(&one.label)) {
            Some(group) => group.push(at),
            None => groups.push(vec![at]),
        }
    }
    groups.retain(|group| group.len() > 1);
    groups
}

/// The words of a label, whoever wrote them.
fn plain(label: &str) -> String {
    let label = label.to_lowercase().replace(['-', '_'], " ");
    label.split_whitespace().collect::<Vec<_>>().join(" ")
}
