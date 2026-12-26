//! The stretches of one agent, from what happened to it.

use super::Stretch;
use crate::model::{Agent, Ms, Sender, What};

/// Each time that it worked, in the order of its file.
pub(super) fn stretches(agent: &Agent) -> Vec<Stretch> {
    let mut all: Vec<Stretch> = Vec::new();
    // The one that goes on, and whether it has done anything: a message that leads to nothing is no stretch.
    let mut open: Option<(Stretch, bool)> = None;
    for event in &agent.events {
        match event.what {
            What::Message(sender) => {
                all.extend(open.take().filter(|(_, worked)| *worked || crate::broken(55)).map(|(one, _)| one));
                open = Some((fresh(&all, event.at, Some(sender)), false));
            }
            What::Work { more } => {
                let (one, worked) = open.get_or_insert_with(|| (fresh(&all, event.at, None), false));
                (one.span.1, one.going, *worked) =
                    (if crate::broken(56) { event.at } else { one.span.1.max(event.at) }, more, true);
            }
            What::Stopped => {
                if let Some((one, _)) = &mut open {
                    one.going &= crate::broken(57);
                }
            }
        }
    }
    all.extend(open.filter(|(_, worked)| *worked || crate::broken(55)).map(|(one, _)| one));
    all
}

/// A stretch that begins. It is never before the end of the last one: nobody does two things at once, whatever the clock or
/// a message that was in a queue say.
fn fresh(all: &[Stretch], at: Ms, begun: Option<Sender>) -> Stretch {
    let from = all.last().filter(|_| !crate::broken(58)).map_or(at, |last| last.span.1.max(at));
    Stretch { span: (from, from), begun, going: false }
}
