//! How things are, for people, for programs and for Prometheus.

use crate::queue::size;
use lab_core::event::HostSample;
use serde::{Deserialize, Serialize};
use std::fmt::Write;

/// How things are.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Status {
    /// The process of the server.
    pub pid: u32,
    /// How long it has been there, in seconds.
    pub up_s: f64,
    /// How many processors it gives.
    pub cpus: u32,
    /// How many of them are promised to somebody.
    pub cpus_reserved: u32,
    /// How many go around in the jobserver.
    pub tokens: u32,
    /// How many of those nobody has.
    pub tokens_free: u32,
    /// Memory that always stays free.
    pub memory_reserve_bytes: u64,
    /// The machine, the last time that somebody had to know.
    pub machine: HostSample,
    /// Who has a turn.
    pub active: Vec<Turn>,
    /// Who waits, in their order.
    pub waiting: Vec<Turn>,
    /// The services.
    pub services: Vec<ServiceStatus>,
    /// Since it started.
    pub totals: Totals,
}

/// Somebody who has a turn, or waits for it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Turn {
    /// Their number.
    pub ticket: u64,
    /// What it is.
    pub label: String,
    /// How many processors.
    pub cpus: u32,
    /// How much memory they said.
    pub memory_bytes: u64,
    /// How much they use, if somebody has looked.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub memory_used_bytes: Option<u64>,
    /// How long they have been there, or have waited, in seconds.
    pub for_s: f64,
    /// Why they wait.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub why: Option<String>,
}

/// A service.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ServiceStatus {
    /// Its name.
    pub name: String,
    /// `starting`, `ready`, `failing` or `stopping`.
    pub state: String,
    /// Its first process, if there is one.
    pub pid: Option<u32>,
    /// How many use it.
    pub users: usize,
    /// How many times it was started again.
    pub restarts: u32,
}

/// What has happened since it started.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct Totals {
    /// How many asked for a turn.
    pub asked: u64,
    /// How many got it.
    pub granted: u64,
    /// How many gave up before.
    pub gave_up: u64,
    /// How many ended with something else than 0, or without saying it.
    pub failed: u64,
    /// All the waiting of those that got a turn, in seconds.
    pub waited_s: f64,
}

impl Status {
    /// For people.
    pub fn text(&self) -> String {
        let mut out = String::new();
        let memory = self.machine.memory_available_bytes.map_or("unknown".to_owned(), size);
        let disk = self.machine.disk_waiting.map_or("unknown".to_owned(), |share| format!("{:.0}%", share * 100.0));
        let _ = writeln!(
            out,
            "{} of {} processors promised, {} of {} free in the jobserver, {memory} of memory available, \
             waiting for the disk: {disk}",
            self.cpus_reserved, self.cpus, self.tokens_free, self.tokens
        );
        for one in &self.active {
            let used = one.memory_used_bytes.map(|used| format!(", uses {}", size(used))).unwrap_or_default();
            let _ = writeln!(
                out,
                "  runs   #{:<4} {:>7.0} s  {} ({} cpu, {}{used})",
                one.ticket,
                one.for_s,
                one.label,
                one.cpus,
                size(one.memory_bytes)
            );
        }
        for one in &self.waiting {
            let why = one.why.as_deref().unwrap_or("unknown");
            let _ = writeln!(out, "  waits  #{:<4} {:>7.0} s  {}: {why}", one.ticket, one.for_s, one.label);
        }
        for one in &self.services {
            let _ = writeln!(
                out,
                "  service {} is {}, {} use it, started again {} times",
                one.name, one.state, one.users, one.restarts
            );
        }
        let all = &self.totals;
        let mean = if all.granted > 0 { all.waited_s / all.granted as f64 } else { 0.0 };
        let _ = writeln!(
            out,
            "{} turns given, {} failed, {} gave up, {mean:.1} s of waiting on average",
            all.granted, all.failed, all.gave_up
        );
        out
    }

    /// For Prometheus, in its text format.
    pub fn prometheus(&self) -> String {
        let mut out = String::new();
        let mut one = |name: &str, kind: &str, help: &str, value: f64| {
            let _ = writeln!(
                out,
                "# HELP cc_resources_{name} {help}\n# TYPE cc_resources_{name} {kind}\ncc_resources_{name} {value}"
            );
        };
        let totals = &self.totals;
        one("cpus", "gauge", "Processors that are given.", f64::from(self.cpus));
        one("cpus_reserved", "gauge", "Processors that are promised.", f64::from(self.cpus_reserved));
        one("jobserver_tokens", "gauge", "Tokens that go around.", f64::from(self.tokens));
        one("jobserver_tokens_free", "gauge", "Tokens that nobody has.", f64::from(self.tokens_free));
        one("active", "gauge", "Commands that have a turn.", self.active.len() as f64);
        one("waiting", "gauge", "Commands that wait for a turn.", self.waiting.len() as f64);
        let longest = self.waiting.iter().map(|one| one.for_s).fold(0.0, f64::max);
        one("waiting_longest_seconds", "gauge", "How long the one that has waited most has waited.", longest);
        one("asked_total", "counter", "Commands that asked for a turn.", totals.asked as f64);
        one("granted_total", "counter", "Commands that got a turn.", totals.granted as f64);
        one("gave_up_total", "counter", "Commands that went before their turn.", totals.gave_up as f64);
        one("failed_total", "counter", "Commands that ended badly.", totals.failed as f64);
        one("waited_seconds_total", "counter", "All the waiting of those that got a turn.", totals.waited_s);
        if let Some(available) = self.machine.memory_available_bytes {
            one("memory_available_bytes", "gauge", "Memory for whoever asks.", available as f64);
        }
        if let Some(waiting) = self.machine.disk_waiting {
            one("disk_waiting_ratio", "gauge", "How much of the time is waiting for a disk.", waiting);
        }
        if !self.services.is_empty() {
            for (name, kind, help) in [
                ("service_ready", "gauge", "Whether the service is ready."),
                ("service_users", "gauge", "How many use the service."),
                ("service_restarts_total", "counter", "How many times it was started again."),
            ] {
                let _ = writeln!(out, "# HELP cc_resources_{name} {help}\n# TYPE cc_resources_{name} {kind}");
                for service in &self.services {
                    let value = match name {
                        "service_ready" => u64::from(service.state == "ready"),
                        "service_users" => service.users as u64,
                        _ => u64::from(service.restarts),
                    };
                    let _ = writeln!(out, "cc_resources_{name}{{service=\"{}\"}} {value}", escape(&service.name));
                }
            }
        }
        out
    }
}

/// A value of a label, as Prometheus wants it.
fn escape(text: &str) -> String {
    text.replace('\\', "\\\\").replace('"', "\\\"").replace('\n', "\\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prometheus_gets_a_type_and_a_value_for_each_name() {
        let status = Status {
            cpus: 8,
            services: vec![ServiceStatus {
                name: "a\"b".into(),
                state: "ready".into(),
                users: 2,
                ..Default::default()
            }],
            ..Default::default()
        };
        let text = status.prometheus();
        assert!(text.contains("# TYPE cc_resources_cpus gauge\ncc_resources_cpus 8\n"), "{text}");
        assert!(text.contains("cc_resources_service_users{service=\"a\\\"b\"} 2\n"), "{text}");
        for line in text.lines().filter(|line| !line.starts_with('#')) {
            let (name, value) = line.rsplit_once(' ').unwrap();
            assert!(value.parse::<f64>().is_ok(), "{line}");
            let name = name.split('{').next().unwrap();
            assert_eq!(text.matches(&format!("# TYPE {name} ")).count(), 1, "{line}");
        }
    }

    #[test]
    fn people_see_who_waits_and_why() {
        let turn = Turn { ticket: 3, label: "cargo test".into(), why: Some("too hot".into()), ..Default::default() };
        let machine = HostSample { disk_waiting: Some(0.854), ..Default::default() };
        let status = Status { waiting: vec![turn], machine, ..Default::default() };
        let text = status.text();
        assert!(text.contains("waiting for the disk: 85%"), "{text}");
        assert!(status.prometheus().contains("cc_resources_disk_waiting_ratio 0.854\n"));
        assert!(text.contains("cargo test: too hot"), "{text}");
        assert!(text.contains("unknown of memory"), "{text}");
    }
}
