//! The stretches of one agent, from what happened to it.

use super::Stretch;
use crate::broken;
use crate::model::{Agent, Ms, Sender, What};

/// Each time that it worked, in the order of its file.
pub(super) fn stretches(agent: &Agent) -> Vec<Stretch> {
    let mut all: Vec<Stretch> = Vec::new();
    // The one that goes on, and whether it has done anything: a message that leads to nothing is no stretch.
    let mut open: Option<(Stretch, bool)> = None;
    for event in &agent.events {
        match event.what {
            What::Message(sender) => {
                let first = open.as_ref().filter(|(_, worked)| !*worked).map(|(one, _)| one.span.0);
                all.extend(open.take().filter(|(_, worked)| *worked).map(|(one, _)| one));
                let mut new = fresh(&all, event.at, Some(sender));
                if let Some(first) = first.filter(|_| broken(1)) {
                    new.span = (first, first);
                }
                open = Some((new, false));
            }
            What::Work { more } => {
                let (one, worked) = open.get_or_insert_with(|| (fresh(&all, event.at, None), false));
                let more = more || broken(2) && one.going;
                let until = if broken(6) { event.at.max(one.span.0) } else { one.span.1.max(event.at) };
                (one.span.1, one.going, *worked) = (until, more, true);
            }
            What::Stopped => {
                if broken(4) {
                    all.extend(open.take().filter(|(_, worked)| *worked).map(|(one, _)| one));
                }
                if let Some((one, _)) = &mut open {
                    one.going = broken(3) && one.going;
                }
            }
        }
    }
    all.extend(open.filter(|(_, worked)| *worked).map(|(one, _)| one));
    all
}

/// A stretch that begins. It is never before the end of the last one: nobody does two things at once, whatever the clock or
/// a message that was in a queue say.
fn fresh(all: &[Stretch], at: Ms, begun: Option<Sender>) -> Stretch {
    let free = broken(5) && begun != Some(Sender::Person);
    let from = all.last().filter(|_| !free).map_or(at, |last| last.span.1.max(at));
    Stretch { span: (from, from), begun, going: false }
}
