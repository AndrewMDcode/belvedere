//! Demo: build a sample Downloads folder and show what the 3 rules would do.
//! Run: cargo run --example dry_run
use belvedere_core::*;
use filetime::{set_file_mtime, FileTime};
use std::{fs, path::Path, time::{Duration, SystemTime}};

fn touch(dir: &Path, name: &str, age_days: u64) {
    let p = dir.join(name);
    fs::write(&p, b"x").unwrap();
    let t = SystemTime::now() - Duration::from_secs(age_days * 86_400);
    set_file_mtime(&p, FileTime::from_system_time(t)).unwrap();
}

fn main() {
    let dir = std::env::temp_dir().join("belvedere-demo");
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    for (n, age) in [("sales-2026-11.csv", 40), ("comps.csv", 20), ("rent-roll.csv", 3),
        ("lease-draft.pdf", 5), ("survey.PDF", 30), ("Rogue-invoice.xlsx", 2), ("notes.txt", 50)] {
        touch(&dir, n, age);
    }
    let rules = vec![
        Rule { name: "Old CSV to Recycle Bin (not modified in 14 days)".into(), folder: dir.clone(), enabled: true, recursive: false,
            match_mode: MatchMode::All, action: Action::Recycle,
            conditions: vec![
                Condition::Text { subject: TextSubject::Extension, test: TextTest::Is("csv".into()) },
                Condition::Modified { test: DateTest::NotInTheLast, amount: 14, unit: TimeUnit::Days }] },
        Rule { name: "PDF files to PDF folder".into(), folder: dir.clone(), enabled: true, recursive: false,
            match_mode: MatchMode::All, action: Action::Move { destination: "PDF".into() },
            conditions: vec![Condition::Text { subject: TextSubject::Extension, test: TextTest::Is("pdf".into()) }] },
        Rule { name: "Names with Rogue to Delete folder".into(), folder: dir.clone(), enabled: true, recursive: false,
            match_mode: MatchMode::All, action: Action::Move { destination: "Delete".into() },
            conditions: vec![Condition::Text { subject: TextSubject::Name, test: TextTest::Contains("Rogue".into()) }] },
    ];
    println!("DRY RUN (nothing is changed)\nFolder: {}\n", dir.display());
    for r in &rules {
        println!("Rule: {}", r.name);
        let p = plan(r, &PlanOptions::default()).unwrap();
        if p.is_empty() { println!("  no files match"); }
        for a in p {
            let what = match &a.action { Action::Recycle => "send to Recycle Bin".to_string(),
                _ => format!("move to {}", a.target.as_ref().unwrap().parent().unwrap().file_name().unwrap().to_string_lossy()) };
            println!("  {}  ->  {}", a.file.file_name().unwrap().to_string_lossy(), what);
        }
        println!();
    }
}
