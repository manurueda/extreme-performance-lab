//! Numbers in the place of names, for who shows an answer to somebody else.
//!
//! They change in the answer, before anybody writes it: so no way of writing it can forget one.

use crate::answer::{By, Compared, Group, Row, Shown};
use crate::facts::MAIN;

/// The projects of one answer, in the order in which they come out. The same one has always the same number, and in
/// another answer it can have another.
#[derive(Debug, Default)]
pub struct Names {
    projects: Vec<String>,
}

impl Names {
    /// What nobody knows has no number.
    fn project(&mut self, name: &mut Option<String>) {
        let Some(name) = name else { return };
        let at = self.projects.iter().position(|one| one == name).unwrap_or_else(|| {
            self.projects.push(name.clone());
            self.projects.len() - 1
        });
        *name = format!("project {}", at + 1);
    }

    /// What `list` answers.
    pub fn rows(mut self, rows: &mut [Row]) {
        rows.iter_mut().for_each(|row| self.project(&mut row.project));
    }

    /// What `show` answers. An agent without a name gets a number too, and the main one is always the main one.
    pub fn shown(mut self, shown: &mut Shown) {
        self.project(&mut shown.row.project);
        for (at, agent) in shown.by_agent.iter_mut().filter(|agent| agent.agent != MAIN).enumerate() {
            agent.name = Some(format!("agent {}", at + 1));
        }
    }

    /// What `cost` answers.
    pub fn groups(mut self, groups: &mut [Group]) {
        groups.iter_mut().filter(|group| group.by == By::Project).for_each(|group| self.project(&mut group.key));
    }

    /// What `compare` answers.
    pub fn compared(mut self, compared: &mut Compared) {
        self.project(&mut compared.a.project);
        self.project(&mut compared.b.project);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::example;

    #[test]
    fn the_same_project_has_the_same_number() {
        let row = |project: Option<&str>| Row { project: project.map(str::to_owned), ..example::resumed_row() };
        let mut rows = [row(Some("shop")), row(None), row(Some("garden")), row(Some("shop"))];
        Names::default().rows(&mut rows);
        let names: Vec<_> = rows.iter().map(|row| row.project.as_deref()).collect();
        assert_eq!(names, [Some("project 1"), None, Some("project 2"), Some("project 1")]);

        let mut compared = Compared { a: row(Some("shop")), b: row(Some("garden")), ..example::compared() };
        Names::default().compared(&mut compared);
        assert_eq!(
            (compared.a.project.unwrap(), compared.b.project.unwrap()),
            ("project 1".into(), "project 2".into())
        );
    }

    #[test]
    fn an_agent_without_a_name_has_a_number_too() {
        let mut shown = example::shown();
        shown.by_agent[2].name = None;
        Names::default().shown(&mut shown);
        let names: Vec<_> = shown.by_agent.iter().map(|agent| agent.called()).collect();
        assert_eq!(names, ["main", "agent 1", "agent 2", "agent 3", "agent 4"]);
    }

    #[test]
    fn only_a_project_is_a_name_of_somebody() {
        for by in [By::Day, By::Model, By::Agent] {
            let mut groups = example::costs(by);
            Names::default().groups(&mut groups);
            assert_eq!(groups, example::costs(by));
        }
    }
}
