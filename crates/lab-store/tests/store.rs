//! The database, what is put away and what is deleted, with real files.
#![allow(missing_docs)]

use lab_core::clock::{Clock, ManualClock};
use lab_core::event::{Body, Event, Source, Usage};
use lab_core::lab::Lab;
use lab_core::measure::{Measure, Unit};
use lab_core::private::sha256;
use lab_core::run::{Dataset, Outcome, RunRecord, example};
use lab_core::{Observed, RunId, jsonl};
use lab_store::rest::{Rest, What, rest};
use lab_store::{Did, Error, Raw, Store, Which};
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::Path;
use std::time::Duration;

struct Place {
    folder: tempfile::TempDir,
    lab: Lab,
}

fn place(config: &str) -> Place {
    let folder = tempfile::tempdir().unwrap();
    std::fs::write(folder.path().join("lab.toml"), config).unwrap();
    let lab = Lab::open(folder.path()).unwrap();
    Place { folder, lab }
}

/// A run with three events, one of them out of order, and a measure.
fn run(lab: &Lab, id: &str, change: impl FnOnce(&mut RunRecord)) -> RunRecord {
    let mut record = RunRecord { run_id: id.into(), dataset: Dataset::Real, ..example("A", 1000.0) };
    let folder = lab.run(&record.run_id);
    let clock = ManualClock::new();
    let event = |body| {
        clock.advance(Duration::from_secs(1));
        Event::new(clock.now(), Source::Harness, body)
    };
    let all = [event(Body::PromptSent), event(Body::FirstDelivery), event(Body::SentBack { round: 1 })];
    let mut file = jsonl::Writer::open(folder.join("events.jsonl")).unwrap();
    for at in [0, 2, 1] {
        file.write(&all[at]).unwrap();
    }
    let mut measure = Measure::new("shell.start");
    measure.sample("wall_ms", Unit::Ms, 1.25);
    jsonl::Writer::open(folder.join("measures.jsonl")).unwrap().write(&measure).unwrap();
    for name in ["events.jsonl", "measures.jsonl"] {
        record.files.insert(name.to_owned(), sha256(&std::fs::read(folder.join(name)).unwrap()));
    }
    change(&mut record);
    record.write(&folder).unwrap();
    record
}

#[test]
fn a_run_gets_in_once() {
    let Place { lab, folder } = place("");
    let record = run(&lab, "r-1", |record| {
        record.metrics.insert("agents_peak".into(), Observed::estimated(48.0, "overlap"));
        record.usage = Observed::Known(Usage { input: 1, output: 2, cache_read: 3, cache_write: 4 });
    });
    let id = &record.run_id;
    let mut store = Store::open(&lab).unwrap();
    let first = store.import(id).unwrap();
    assert_eq!((first.did, first.raw, first.broken, first.notes.len()), (Did::New, Raw::Here, 0, 0));
    assert_eq!(store.import(id).unwrap().did, Did::Nothing);
    // Another program does not do it again either.
    assert_eq!(Store::open(&lab).unwrap().import(id).unwrap().did, Did::Nothing);

    let which = Which::of(Dataset::Real);
    assert_eq!(store.runs(&which).unwrap(), std::slice::from_ref(&record));
    let events = store.events(id).unwrap();
    assert_eq!(
        events.iter().map(|event| &event.body).collect::<Vec<_>>(),
        [&Body::PromptSent, &Body::FirstDelivery, &Body::SentBack { round: 1 }]
    );
    let peak = &store.history("agents_peak", &which).unwrap()[0];
    assert_eq!(peak.value, Observed::estimated(48.0, "overlap"));
    assert_eq!(peak.at, record.started.utc);
    assert_eq!(store.history("tvc_ms", &which).unwrap()[0].value, Observed::Known(1000.0));
    assert_eq!(store.history("cache_read_tokens", &which).unwrap()[0].value, Observed::Known(3.0));
    assert_eq!(store.measures(&which, Some("shell.start")).unwrap().len(), 1);
    assert_eq!(store.measures(&which, Some("net.tls")).unwrap().len(), 0);
    assert_eq!(store.measures(&which, None).unwrap().len(), 1);
    let mode = std::fs::metadata(folder.path().join("data/lab.db")).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o600);
}

#[test]
fn what_changes_is_read_again_and_said() {
    let Place { lab, folder: _folder } = place("");
    let mut record = run(&lab, "r-1", |_| {});
    let mut store = Store::open(&lab).unwrap();
    store.import(&record.run_id).unwrap();
    record.outcome = Outcome::Rejected { failed: vec!["hidden".into()] };
    record.write(&lab.run(&record.run_id)).unwrap();
    let path = lab.run(&record.run_id).join("events.jsonl");
    let mut text = std::fs::read(&path).unwrap();
    // One that was cut, and one that is not even text.
    text.extend(b"{\"v\":1,\"mono\n\xff\xfe\n");
    std::fs::write(&path, text).unwrap();

    let again = store.import(&record.run_id).unwrap();
    assert_eq!((again.did, again.broken, again.notes.len()), (Did::Again, 2, 2), "{:?}", again.notes);
    assert_eq!(store.state(&record.run_id).unwrap(), (Raw::Here, again.notes));
    assert_eq!(store.events(&record.run_id).unwrap().len(), 3);
    // It failed, so it has no time, and the history says why.
    let tvc = &store.history("tvc_ms", &Which::of(Dataset::Real)).unwrap()[0].value;
    assert_eq!(*tvc, Observed::unknown("the work was not accepted: rejected"));
}

#[test]
fn datasets_are_mixed_only_by_name() {
    let Place { lab, folder: _folder } = place("");
    for (id, dataset) in [("r-1", Dataset::Real), ("r-2", Dataset::Simulated), ("r-3", Dataset::Demo)] {
        run(&lab, id, |record| record.dataset = dataset);
    }
    let mut store = Store::open(&lab).unwrap();
    assert_eq!(store.import_all().unwrap().new, 3);
    let names = |which: &Which| store.runs(which).unwrap().iter().map(|run| run.run_id.to_string()).collect::<Vec<_>>();
    assert_eq!(names(&Which::of(Dataset::Real)), ["r-1"]);
    assert_eq!(names(&Which::of(Dataset::Real).and(Dataset::Simulated)), ["r-1", "r-2"]);
    assert_eq!(store.metrics(&Which::of(Dataset::Demo)).unwrap().iter().filter(|m| m.name == "tvc_ms").count(), 1);
}

#[test]
fn questions_choose_what_they_say() {
    let Place { lab, folder: _folder } = place("");
    for (at, (arm, task)) in [("A", "EP-01"), ("B' OR 1=1 --", "EP-01"), ("A", "EP-02")].into_iter().enumerate() {
        run(&lab, &format!("r-{at}"), |record| {
            record.experiment = Some("EXP-0001".into());
            record.arm = arm.to_owned();
            record.task = Some(task.into());
            record.started = record.started.plus(Duration::from_secs(at as u64 * 60));
            if at == 2 {
                record.problems.push("another model".into());
            }
        });
    }
    let mut store = Store::open(&lab).unwrap();
    store.import_all().unwrap();
    let which = Which::of(Dataset::Real).experiment("EXP-0001");
    let count = |which: Which| store.runs(&which).unwrap().len();
    assert_eq!(count(which.clone()), 3);
    assert_eq!(count(which.clone().valid()), 2);
    assert_eq!(count(which.clone().arm("A")), 2);
    assert_eq!(count(which.clone().arm("B' OR 1=1 --")), 1);
    assert_eq!(count(which.clone().arm("A").task("EP-02")), 1);
    assert_eq!(count(Which::of(Dataset::Real).experiment("EXP-0002")), 0);
    let minute = ManualClock::new().now().plus(Duration::from_secs(60)).utc;
    assert_eq!(count(which.clone().since(minute)), 2);
    assert_eq!(count(which.clone().until(minute)), 1);
    let groups = store.by_arm_and_task(&which).unwrap();
    assert_eq!(groups.len(), 3);
    assert_eq!(groups[&("A".to_owned(), Some("EP-02".into()))][0].run_id.as_str(), "r-2");
}

#[test]
fn many_programs_import_at_once() {
    let Place { lab, folder: _folder } = place("");
    for at in 0..12 {
        run(&lab, &format!("r-{at:02}"), |_| {});
    }
    let new: u64 = std::thread::scope(|scope| {
        let all: Vec<_> = (0..6)
            .map(|_| scope.spawn(|| Store::open(&lab).unwrap().import_all().unwrap()))
            .collect::<Vec<_>>()
            .into_iter()
            .map(|thread| thread.join().unwrap())
            .collect();
        assert!(all.iter().all(|one| one.problems.is_empty() && one.new + one.same == 12), "{all:?}");
        all.iter().map(|one| one.new).sum()
    });
    assert_eq!(new, 12);
    assert_eq!(Store::open(&lab).unwrap().runs(&Which::of(Dataset::Real)).unwrap().len(), 12);
}

#[test]
fn the_database_can_be_made_again() {
    let Place { lab, folder: _folder } = place("");
    let one = run(&lab, "r-1", |_| {});
    run(&lab, "r-2", |_| {});
    std::fs::create_dir_all(lab.run(&"r-3".into())).unwrap();
    std::fs::create_dir_all(lab.experiments()).unwrap();
    let experiment = r#"
        id = "EXP-0001"
        title = "t"
        line = "terminal"
        hypothesis = "h"
        impact = "low"
        owner = "o"
        rollback = "r"
        workload = { kind = "command", command = ["true"] }
        metrics = { primary = "wall_ms" }
    "#;
    std::fs::write(lab.experiments().join("one.toml"), experiment).unwrap();
    std::fs::write(lab.experiments().join("two.toml"), experiment).unwrap();
    std::fs::write(lab.experiments().join("wrong.toml"), "id = 3").unwrap();

    let mut store = Store::open(&lab).unwrap();
    let all = store.import_all().unwrap();
    assert_eq!((all.new, all.unfinished, all.experiments, all.problems.len()), (2, 1, 1, 2), "{all:?}");
    assert_eq!(store.experiments().unwrap()[0].id.as_str(), "EXP-0001");
    assert!(store.experiment(&"EXP-0002".into()).unwrap().is_none());

    std::fs::remove_dir_all(lab.run(&"r-2".into())).unwrap();
    assert_eq!(store.import_all().unwrap().forgotten, 1);
    drop(store);
    for name in ["lab.db-wal", "lab.db-shm"] {
        let _ = std::fs::remove_file(lab.data().join(name));
    }
    std::fs::write(lab.database(), "this is not a database, and it is longer than its header".repeat(100)).unwrap();
    assert!(matches!(Store::open(&lab), Err(Error::Database { .. })));
    let (store, all) = Store::rebuild(&lab).unwrap();
    assert_eq!(all.new, 1);
    assert_eq!(store.runs(&Which::of(Dataset::Real)).unwrap(), [one]);
}

#[test]
fn a_record_that_lies_does_not_get_in() {
    let Place { lab, folder: _folder } = place("");
    run(&lab, "r-1", |record| record.run_id = "r-9".into());
    run(&lab, "r-2", |_| {});
    std::fs::write(lab.run(&"r-2".into()).join("events.jsonl"), {
        let event = Event { v: 99, ..Event::new(ManualClock::new().now(), Source::Cli, Body::PromptSent) };
        serde_json::to_string(&event).unwrap()
    })
    .unwrap();
    let mut store = Store::open(&lab).unwrap();
    let all = store.import_all().unwrap();
    let said: Vec<_> = all.problems.iter().map(|(_, why)| why.as_str()).collect();
    assert!(said[0].contains("the record of r-9") && said[1].contains("version 99"), "{said:?}");
    // Half of a run is worse than none.
    assert!(store.runs(&Which::of(Dataset::Real)).unwrap().is_empty());
}

#[test]
fn nobody_leaves_the_lab_through_a_link() {
    let Place { lab, folder: _folder } = place("keep = { raw_days = 0, runs_days = 0 }");
    let elsewhere = tempfile::tempdir().unwrap();
    std::fs::write(elsewhere.path().join("precious"), "mine").unwrap();
    let record = run(&lab, "r-1", |_| {});
    symlink(elsewhere.path(), lab.run(&record.run_id).join("way-out")).unwrap();
    symlink(elsewhere.path(), lab.runs().join("r-2")).unwrap();
    let mut store = Store::open(&lab).unwrap();
    assert_eq!(store.import_all().unwrap().problems.len(), 1);
    assert!(store.import(&"../runs/r-1".into()).is_err());
    let plan = store.overdue(jiff::Timestamp::now()).unwrap();
    assert_eq!((plan.goes.len(), plan.stays.len()), (1, 1));
    store.delete(&plan).unwrap();
    assert!(!lab.run(&record.run_id).exists());
    assert_eq!(std::fs::read_to_string(elsewhere.path().join("precious")).unwrap(), "mine");

    // Neither with the database.
    drop(store);
    std::fs::remove_file(lab.database()).unwrap();
    symlink(elsewhere.path().join("lab.db"), lab.database()).unwrap();
    assert!(Store::open(&lab).is_err());
    assert!(!elsewhere.path().join("lab.db").exists());
}

#[expect(deprecated, reason = "the keys that people have")]
fn old_key() -> (String, String) {
    use age::secrecy::ExposeSecret;
    let key = age::x25519::Identity::generate();
    (key.to_public().to_string(), key.to_string().expose_secret().to_owned())
}

fn new_key() -> (String, String) {
    use age::secrecy::ExposeSecret;
    let key = age::pq::Identity::generate();
    (key.to_public().to_string(), key.to_string().expose_secret().to_owned())
}

#[test]
fn what_is_put_away_can_be_opened_by_its_owners() {
    for keys in [[old_key(), old_key()], [new_key(), new_key()]] {
        let Place { lab, folder: _folder } = place(&format!("encrypt_to = [{:?}, {:?}]", keys[0].0, keys[1].0));
        let record = run(&lab, "r-1", |_| {});
        let folder = lab.run(&record.run_id);
        std::fs::create_dir(folder.join("checks")).unwrap();
        let large: Vec<u8> = (0..300_000_u32).map(|at| (at % 251) as u8).collect();
        std::fs::write(folder.join("checks/stdout.txt"), &large).unwrap();
        let mut store = Store::open(&lab).unwrap();
        store.import_all().unwrap();

        let away = store.put_away(&record.run_id).unwrap();
        assert_eq!(
            away.files,
            ["checks/stdout.txt.age", "events.jsonl.age", "measures.jsonl.age"].map(|name| Path::new(name).to_owned())
        );
        assert!(!folder.join("events.jsonl").exists() && !folder.join("checks/stdout.txt").exists());
        assert!(
            !std::fs::read(folder.join("checks/stdout.txt.age")).unwrap().windows(64).any(|part| part == &large[..64])
        );
        for (_, secret) in &keys {
            let mut text = Vec::new();
            let file = Path::new("events.jsonl.age");
            let hash = lab_store::away::take_out(&lab, &record.run_id, file, secret, &mut text).unwrap();
            assert_eq!(hash, record.files["events.jsonl"]);
            let mut back = Vec::new();
            let file = Path::new("checks/stdout.txt.age");
            lab_store::away::take_out(&lab, &record.run_id, file, secret, &mut back).unwrap();
            assert!(back == large);
        }
        let stranger = old_key().1;
        let file = Path::new("events.jsonl.age");
        assert!(lab_store::away::take_out(&lab, &record.run_id, file, &stranger, &mut Vec::new()).is_err());

        // The numbers stay, and whoever wants the events hears what became of them.
        assert_eq!(store.runs(&Which::of(Dataset::Real)).unwrap().len(), 1);
        assert!(matches!(store.events(&record.run_id), Err(Error::NotHere { raw: Raw::Away, .. })));
        assert_eq!(store.put_away(&record.run_id).unwrap().files.len(), 0);
        // Nobody writes over what is there.
        std::fs::write(folder.join("events.jsonl"), "").unwrap();
        assert_eq!(store.put_away(&record.run_id).unwrap().files, [Path::new("events.jsonl.2.age")]);
        assert_eq!(store.state(&record.run_id).unwrap().0, Raw::Away);
    }
}

fn line(utc: &str) -> String {
    format!("{{\"v\":1,\"utc\":\"{utc}\"}}\n")
}

/// What there can be apart from the runs: a log, a profile, and events. Those have old lines, one that was cut, one
/// from when the clock was wrong and a new one, that this gives: it is of 20 days from now.
fn others(lab: &Lab, now: jiff::Timestamp) -> String {
    std::fs::create_dir_all(lab.data().join("logs")).unwrap();
    std::fs::create_dir_all(lab.data().join("profiles/p/deep")).unwrap();
    std::fs::create_dir_all(lab.data().join("cache")).unwrap();
    for (name, text) in [
        ("logs/a.log", "all of it"),
        ("profiles/p/deep/x", "all of it"),
        ("resources.old.log", "all of it"),
        ("cache/x", "again"),
        ("mine.txt", "mine"),
    ] {
        std::fs::write(lab.data().join(name), text).unwrap();
    }
    let days = Duration::from_secs(20 * 24 * 3600);
    let (wrong, old) = (line("2999-01-01T00:00:00Z"), line("2020-01-01T00:00:00Z"));
    let new = line(&now.saturating_add(days).unwrap().to_string());
    std::fs::write(lab.data().join("telemetry.jsonl"), format!("{wrong}{old}{{\"cut\n{old}{new}")).unwrap();
    new
}

#[test]
fn what_is_not_of_a_run_has_an_end_too() {
    let Place { lab, folder: _folder } = place("keep = { raw_days = 30, runs_days = 365 }");
    let now = jiff::Timestamp::now();
    let new = others(&lab, now);
    let later = now.saturating_add(Duration::from_secs(31 * 24 * 3600)).unwrap();
    let there = |name: &str| lab.data().join(name).exists();
    let paths = |rest: &Rest| rest.goes.iter().map(|one| one.path.display().to_string()).collect::<Vec<_>>();

    // Today only the old lines are old.
    let today = rest(&lab, What::Delete, false, now).unwrap();
    assert_eq!(paths(&today), ["data/telemetry.jsonl"]);
    assert!(today.goes[0].lines && today.failed.is_empty(), "{today:?}");
    assert_eq!((today.caches[0].bytes, today.caches[0].how), (5, "cc-cache gc"));
    assert_eq!(today.stays[0].0, Path::new("data/mine.txt"));

    // Somebody still writes to one of them.
    let writes = lab_core::kept::append(&lab.data().join("logs/a.log")).unwrap();
    let gone = rest(&lab, What::Delete, true, later).unwrap();
    assert_eq!(paths(&gone), ["data/profiles/p", "data/resources.old.log", "data/telemetry.jsonl"]);
    assert!(gone.stays.iter().any(|(path, why)| path == Path::new("data/logs/a.log") && why.contains("writes")));
    assert!(there("logs/a.log") && !there("profiles/p") && !there("resources.old.log"));
    assert!(there("cache/x") && there("mine.txt"));
    assert_eq!(std::fs::read_to_string(lab.data().join("telemetry.jsonl")).unwrap(), new);
    drop(writes);
    assert_eq!(paths(&rest(&lab, What::Delete, true, later).unwrap()), ["data/logs/a.log"]);
}

#[test]
fn what_is_not_of_a_run_can_be_put_away_too() {
    let (public, _) = old_key();
    let Place { lab, folder: _folder } = place(&format!("encrypt_to = [{public:?}]"));
    let now = jiff::Timestamp::now();
    let new = others(&lab, now);
    let seven = rest(&lab, What::Encrypt(7), true, now).unwrap();
    assert_eq!((seven.goes.len(), seven.failed.len()), (1, 0), "{seven:?}");
    assert_eq!(std::fs::read_to_string(lab.data().join("telemetry.jsonl")).unwrap(), new);
    // Now all of it, also what says that it is of another day. What was just written is younger than `now`.
    let soon = now.saturating_add(Duration::from_secs(3600)).unwrap();
    assert_eq!(rest(&lab, What::Encrypt(0), true, soon).unwrap().goes.len(), 4);
    let names = |folder: &str| -> Vec<String> {
        let all = std::fs::read_dir(lab.data().join(folder)).unwrap();
        let mut all: Vec<_> = all.map(|one| one.unwrap().file_name().into_string().unwrap()).collect();
        all.sort();
        all
    };
    assert_eq!((names("logs"), names("profiles/p/deep")), (vec!["a.log.age".to_owned()], vec!["x.age".to_owned()]));
    let top = names("");
    assert!(
        top.contains(&"resources.old.log.age".to_owned()) && !top.contains(&"telemetry.jsonl".to_owned()),
        "{top:?}"
    );
    assert_eq!(top.iter().filter(|name| name.starts_with("telemetry.") && name.ends_with(".jsonl.age")).count(), 2);
    assert!(rest(&lab, What::Encrypt(0), true, soon).unwrap().goes.is_empty());

    // It stays as long as the record of a run would.
    let after = |days: u64| now.saturating_add(Duration::from_secs(days * 24 * 3600)).unwrap();
    assert!(rest(&lab, What::Delete, false, after(100)).unwrap().goes.is_empty());
    assert_eq!(rest(&lab, What::Delete, false, after(366)).unwrap().goes.len(), 5);
}

#[test]
fn a_private_key_in_the_wrong_place_is_not_said() {
    for (_, key) in [old_key(), new_key()] {
        let Place { lab, .. } = &place(&format!("encrypt_to = [{key:?}]"));
        let record = run(lab, "r-1", |_| {});
        let why = Store::open(lab).unwrap().put_away(&record.run_id).unwrap_err().to_string();
        assert!(why.contains("not a public key") && !why.contains(&key[20..]), "{why}");
    }
}

#[test]
fn nothing_is_put_away_for_nobody() {
    let nobody = place("");
    let wrong = place("encrypt_to = [\"age1nonsense\"]");
    for Place { lab, .. } in [&nobody, &wrong] {
        let record = run(lab, "r-1", |_| {});
        let mut store = Store::open(lab).unwrap();
        assert!(matches!(store.put_away(&record.run_id), Err(Error::Encryption(_))));
        assert!(lab.run(&record.run_id).join("events.jsonl").exists());
        // A run that goes on needs its files.
        let going = RunId::from("r-2");
        jsonl::Writer::open(lab.run(&going).join("events.jsonl")).unwrap();
        assert!(store.put_away(&going).unwrap_err().to_string().contains("has not ended"));
    }
}

#[test]
fn things_go_when_their_time_has_come_and_somebody_asks() {
    let (public, _) = old_key();
    let Place { lab, folder: _folder } =
        place(&format!("encrypt_to = [{public:?}]\nkeep = {{ raw_days = 30, runs_days = 365 }}"));
    let day = |days: u64| Duration::from_secs(days * 24 * 3600);
    let start = ManualClock::new().now();
    let old = run(&lab, "r-old", |_| {}).run_id;
    let sealed = run(&lab, "r-sealed", |_| {}).run_id;
    let young = run(&lab, "r-young", |record| record.started = start.plus(day(20))).run_id;
    // Of this one nobody knows when it began, only that nobody has touched it since today.
    let abandoned = RunId::from("r-abandoned");
    jsonl::Writer::open(lab.run(&abandoned).join("events.jsonl")).unwrap().write(&1).unwrap();
    let mut store = Store::open(&lab).unwrap();
    store.import_all().unwrap();
    store.put_away(&sealed).unwrap();

    let at = |days: u64| start.plus(day(days)).utc;
    assert_eq!(store.overdue(at(29)).unwrap().goes, []);
    let plan = store.overdue(at(31)).unwrap();
    let goes: Vec<_> = plan.goes.iter().filter(|one| one.run != abandoned).collect();
    assert_eq!(goes.len(), 1, "{plan:?}");
    assert_eq!((&goes[0].run, goes[0].whole, goes[0].files.len()), (&old, false, 2));
    assert!(lab.run(&old).join("events.jsonl").exists(), "a plan deletes nothing");
    let deleted = store.delete(&plan).unwrap();
    assert!(deleted.changed.is_empty() && deleted.files >= 2);
    assert!(!lab.run(&old).join("events.jsonl").exists());
    assert!(matches!(store.events(&old), Err(Error::NotHere { raw: Raw::Gone, .. })));
    assert_eq!(store.runs(&Which::of(Dataset::Real)).unwrap().len(), 3);

    let plan = store.overdue(at(366)).unwrap();
    // Somebody writes in one of them after the plan, and that one stays.
    std::fs::write(lab.run(&sealed).join("more.txt"), "wait").unwrap();
    let deleted = store.delete(&plan).unwrap();
    assert_eq!(deleted.changed, std::slice::from_ref(&sealed));
    assert!(!lab.run(&old).exists() && lab.run(&sealed).exists() && lab.run(&young).join("run.json").exists());
    let left: Vec<_> = store.runs(&Which::of(Dataset::Real)).unwrap().into_iter().map(|run| run.run_id).collect();
    assert_eq!(left, [sealed, young]);
    // The abandoned one is of today by the clock of the disk, whatever the clock of this test says.
    let far = jiff::Timestamp::now().saturating_add(day(400)).unwrap();
    store.delete(&store.overdue(far).unwrap()).unwrap();
    assert_eq!(std::fs::read_dir(lab.runs()).unwrap().count(), 0);
}
