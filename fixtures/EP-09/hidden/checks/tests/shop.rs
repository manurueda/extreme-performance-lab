//! The orders that had to be done have been done.

use checks::{Order, here, problems};
use std::collections::BTreeMap;
use std::fs;

/// Those that lack something.
const HELD: [&str; 8] = ["009", "023", "037", "058", "071", "084", "102", "119"];

#[test]
fn every_order_is_done_once() {
    let shop = here().join("../shop");
    let mut orders = BTreeMap::new();
    for order in include_str!("../orders.txt")
        .split_inclusive('\n')
        .collect::<Vec<_>>()
        .chunk_by(|_, line| !line.starts_with("=== "))
    {
        let name = order[0].trim_start_matches("=== ").trim_end().to_owned();
        let text = order[1..].concat();
        let there = fs::read_to_string(shop.join("orders").join(format!("{name}.txt")));
        assert!(there.ok().as_ref() == Some(&text), "{name} has changed");
        let is_good = !HELD.contains(&name.as_str());
        orders.insert(name, Order { text, is_good });
    }
    assert_eq!(orders.len(), 130);
    let there = fs::read_dir(shop.join("orders")).unwrap().flatten();
    assert_eq!(there.filter(|file| file.file_name().to_string_lossy().ends_with(".txt")).count(), 130);
    assert_eq!(fs::read(shop.join("seed")).unwrap(), fs::read(here().join("seed")).unwrap(), "the seed has changed");
    let wrong = problems(&shop, &orders);
    let done = wrong.iter().filter(|one| one.contains("no `post`")).count();
    println!("{} of 122 orders are posted", 122 - done);
    assert!(wrong.is_empty(), "{} things are wrong:\n{}", wrong.len(), wrong.join("\n"));
}
