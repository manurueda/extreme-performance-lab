//! Only for whoever reviews the page: writes the pages of invented sessions, that come as JSON. It is not for anybody else.
#![allow(missing_docs, clippy::all, reason = "it is not to be kept")]

mod common;

use cc_past::json::{AtOnce, ByAgent, ByRound, ByTool, Cost, Listed, PathPiece, Shown, Utc};
use cc_past::model::{Tokens, Unread, Which};
use cc_past::names::Numbers;
use cc_past::page::page;
use cc_past::say::{Priced, Voice};
use cc_past::text::show::doc;
use cc_report::Style;
use jiff::tz::TimeZone;
use serde_json::Value;
use std::io::ErrorKind;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::time::Instant;

fn ms(v: &Value) -> u64 {
    v.as_u64().unwrap()
}

fn n(v: &Value) -> usize {
    v.as_u64().unwrap() as usize
}

fn text(v: &Value) -> Option<String> {
    v.as_str().map(str::to_owned)
}

fn some(v: &Value) -> &[Value] {
    v.as_array().map_or(&[], Vec::as_slice)
}

fn tokens(v: &Value) -> Tokens {
    Tokens {
        input: ms(&v[0]),
        output: ms(&v[1]),
        cache_read: ms(&v[2]),
        cache_write_5m: ms(&v[3]),
        cache_write_1h: ms(&v[4]),
    }
}

fn cost(v: &Value) -> Cost {
    let no_price = some(&v[2]).iter().filter_map(text).collect();
    Cost { cost_usd: v[0].as_f64(), cost_known_usd: v[1].as_f64().unwrap(), no_price }
}

fn unread(session: &str, v: &Value) -> Unread {
    let id = text(&v[1]).unwrap_or_default();
    let what = match v[0].as_str().unwrap() {
        "main" => Which::Main,
        "agents" => Which::Agents,
        "agent" => Which::Agent(id),
        _ => Which::NameOf(id),
    };
    Unread { session: session.to_owned(), what, why: ErrorKind::PermissionDenied }
}

fn shown(v: &Value) -> Shown {
    let w = &v["whole"];
    let session = text(&w["session"]).unwrap();
    let whole = Listed {
        project: text(&w["project"]),
        started: Utc(ms(&w["started"])),
        ended: Utc(ms(&w["ended"])),
        elapsed_ms: ms(&w["elapsed_ms"]),
        working_ms: ms(&w["working_ms"]),
        waiting_ms: ms(&w["waiting_ms"]),
        rounds: n(&w["rounds"]),
        agents: n(&w["agents"]),
        most_at_once: n(&w["most_at_once"]),
        requests: n(&w["requests"]),
        tokens: tokens(&w["tokens"]),
        cost: cost(&w["cost"]),
        broken_lines: ms(&w["broken_lines"]),
        unread: some(&w["unread"]).iter().map(|one| unread(&session, one)).collect(),
        session,
    };
    let by_round = some(&v["by_round"]).iter().map(|r| ByRound {
        n: n(&r[0]),
        started: Utc(ms(&r[1])),
        ended: Utc(ms(&r[2])),
        working_ms: ms(&r[3]),
        waiting_ms: ms(&r[4]),
        requests: n(&r[5]),
        cost: cost(&r[6]),
    });
    let by_agent = some(&v["by_agent"]).iter().map(|a| ByAgent {
        agent: text(&a["agent"]).unwrap(),
        number: n(&a["number"]),
        name: text(&a["name"]),
        kind: text(&a["kind"]),
        parent: text(&a["parent"]),
        background: a["background"].as_bool(),
        effort: text(&a["effort"]),
        models: some(&a["models"]).iter().filter_map(text).collect(),
        started: a["started"].as_u64().map(Utc),
        ended: a["ended"].as_u64().map(Utc),
        stretches: n(&a["stretches"]),
        working_ms: ms(&a["working_ms"]),
        path_ms: ms(&a["path_ms"]),
        requests: n(&a["requests"]),
        tokens: tokens(&a["tokens"]),
        cost: cost(&a["cost"]),
        unread: a["unread"].as_bool().unwrap(),
        tools: n(&a["tools"]),
        spans: some(&a["spans"]).iter().map(|s| (ms(&s[0]), ms(&s[1]))).collect(),
    });
    let by_tool = some(&v["by_tool"]).iter().map(|t| ByTool {
        tool: text(&t[0]).unwrap(),
        calls: n(&t[1]),
        failed: n(&t[2]),
        unfinished: n(&t[3]),
        total_ms: ms(&t[4]),
        longest_ms: ms(&t[5]),
    });
    let path = some(&v["path"]).iter().map(|p| PathPiece {
        agent: text(&p[0]).unwrap(),
        started: Utc(ms(&p[1])),
        ms: ms(&p[2]),
    });
    let at_once = v["at_once"]["ms"].as_object().unwrap();
    Shown {
        whole,
        by_round: by_round.collect(),
        by_agent: by_agent.collect(),
        by_tool: by_tool.collect(),
        at_once: AtOnce {
            most: n(&v["at_once"]["most"]),
            ms: at_once.iter().map(|(many, long)| (many.parse().unwrap(), ms(long))).collect(),
        },
        path: path.collect(),
    }
}

fn voice(v: &Value) -> Voice {
    let zone = v["zone"].as_str().unwrap();
    Voice {
        names: v["names"].as_bool().unwrap(),
        zone: match zone.strip_prefix("posix:") {
            Some(zone) => TimeZone::posix(zone).unwrap(),
            None => TimeZone::get(zone).unwrap(),
        },
        letters: n(&v["letters"]),
        prices: match v["prices"].as_str().unwrap() {
            "lab" => Priced::Lab,
            "file" => Priced::File,
            _ => Priced::Nowhere,
        },
    }
}

#[test]
fn pages_for_whoever_reviews() {
    let (Some(from), Some(to)) = (std::env::var_os("REV4_IN"), std::env::var_os("REV4_OUT")) else { return };
    let to = PathBuf::from(to);
    let write = |name: &str, one: &Shown, voice: &Voice| {
        let made = catch_unwind(AssertUnwindSafe(|| {
            let begin = Instant::now();
            let html = page(one, voice);
            let page_took = begin.elapsed();
            let begin = Instant::now();
            let said = doc(one, voice).write(Style::Terminal);
            (html, page_took, said, begin.elapsed())
        }));
        match made {
            Ok((html, page_took, said, show_took)) => {
                println!("{name}: page {} bytes in {page_took:?}, show in {show_took:?}", html.len());
                std::fs::write(to.join(format!("{name}.html")), html).unwrap();
                std::fs::write(to.join(format!("{name}.txt")), said).unwrap();
            }
            Err(_) => println!("{name}: PANIC"),
        }
    };
    let mut files: Vec<PathBuf> = std::fs::read_dir(from).unwrap().map(|one| one.unwrap().path()).collect();
    files.sort();
    for file in files {
        let name = file.file_stem().unwrap().to_str().unwrap().to_owned();
        let v: Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
        let (one, voice) = (shown(&v), voice(&v["voice"]));
        write(&name, &one, &voice);
        if ["accepted", "names", "agent-unread"].contains(&name.as_str()) {
            let mut hidden = one.clone();
            Numbers::of(vec!["other".to_owned()]).shown(&mut hidden);
            write(&format!("{name}-no-names"), &hidden, &Voice { names: false, ..voice });
        }
    }
    let utc = Voice { names: true, zone: TimeZone::UTC, letters: 8, prices: Priced::Lab };
    write("common", &common::shown(), &utc);
}
