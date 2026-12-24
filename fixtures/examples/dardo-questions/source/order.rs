
/// Question 6, asked of the code itself. `prove.py` puts this at the end of `brain/server/src/session/tests.rs`.
#[tokio::test(flavor = "local", start_paused = true)]
async fn the_answers_say_what_the_app_gets() {
    let truth = std::fs::read_to_string(std::env::var("TRUTH").unwrap()).unwrap();
    let truth: Value = serde_json::from_str(&truth).unwrap();
    for (case, mode, approved) in [
        ("yes", "background", Some(true)),
        ("no", "background", Some(false)),
        ("dry_run", "dry-run", None),
    ] {
        let lines = ScriptedModel::new(["click 10 10\ndone \"paid\"\n", "done\n", "done\n"]);
        let world = World::with(json!({ "mode": mode }), lines, judged_by_words());
        world.say("input.text.append", json!({"text": "pay the invoice"})).await;
        sleep(Duration::from_secs(1)).await;
        let asked = world.app.values("confirm.request", "confirm_id");
        assert_eq!(asked.len(), usize::from(approved.is_some()), "{case}");
        if let Some(approved) = approved {
            let reply = json!({"confirm_id": asked[0], "approved": approved});
            world.say("confirm.reply", reply).await;
            sleep(Duration::from_secs(5)).await;
        }
        let events = world.app.events();
        let first = events.iter().find(|(kind, _)| kind == "computer.safety.started").unwrap();
        let line = first.1["cmd_id"].clone();
        let mut about: Vec<String> = vec![];
        for (kind, data) in events {
            if data["cmd_id"] == line || data["cmds"][0]["cmd_id"] == line {
                let is_last = kind == "clock.report";
                about.push(kind);
                if is_last {
                    break;
                }
            }
        }
        assert_eq!(json!(about), truth["order"][case], "{case}");
    }
}
