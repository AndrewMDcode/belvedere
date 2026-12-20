use belvedere_core::*;
use filetime::{set_file_mtime, FileTime};
use std::fs;
use std::path::Path;
use std::time::{Duration, SystemTime};
use tempfile::tempdir;

fn touch(dir: &Path, name: &str, age_days: u64) {
    let p = dir.join(name);
    fs::write(&p, b"x").unwrap();
    let t = SystemTime::now() - Duration::from_secs(age_days * 86_400);
    set_file_mtime(&p, FileTime::from_system_time(t)).unwrap();
}

fn rule(dir: &Path, conditions: Vec<Condition>, action: Action) -> Rule {
    Rule {
        name: "test".into(),
        folder: dir.to_path_buf(),
        enabled: true,
        recursive: false,
        match_mode: MatchMode::All,
        conditions,
        action,
    }
}

fn names(p: &[PlannedAction]) -> Vec<String> {
    p.iter().map(|a| a.file.file_name().unwrap().to_string_lossy().to_string()).collect()
}

// Rule 1: delete CSV files not modified in 14 days. Safe version: Recycle Bin.
fn rule_old_csv(dir: &Path) -> Rule {
    rule(
        dir,
        vec![
            Condition::Text { subject: TextSubject::Extension, test: TextTest::Is("csv".into()) },
            Condition::Modified { test: DateTest::NotInTheLast, amount: 14, unit: TimeUnit::Days },
        ],
        Action::Recycle,
    )
}

#[test]
fn rule1_plans_only_old_csv() {
    let d = tempdir().unwrap();
    touch(d.path(), "old.csv", 20);
    touch(d.path(), "OLD2.CSV", 15);
    touch(d.path(), "new.csv", 2);
    touch(d.path(), "old.txt", 30);
    let plan = plan(&rule_old_csv(d.path()), &PlanOptions::default()).unwrap();
    assert_eq!(names(&plan), vec!["OLD2.CSV", "old.csv"]);
}

#[test]
fn dry_run_changes_nothing() {
    let d = tempdir().unwrap();
    touch(d.path(), "old.csv", 20);
    plan(&rule_old_csv(d.path()), &PlanOptions::default()).unwrap();
    assert!(d.path().join("old.csv").exists());
}

// Rule 2: move PDFs to a folder "PDF".
fn rule_pdf(dir: &Path) -> Rule {
    rule(
        dir,
        vec![Condition::Text { subject: TextSubject::Extension, test: TextTest::Is("pdf".into()) }],
        Action::Move { destination: "PDF".into() },
    )
}

#[test]
fn rule2_moves_pdf_and_creates_folder() {
    let d = tempdir().unwrap();
    touch(d.path(), "a.pdf", 1);
    touch(d.path(), "b.docx", 1);
    let r = rule_pdf(d.path());
    let plan = plan(&r, &PlanOptions::default()).unwrap();
    assert_eq!(plan.len(), 1);
    let out = apply(&plan[0], &r.folder).unwrap();
    assert!(matches!(out, Outcome::Moved { .. }));
    assert!(d.path().join("PDF/a.pdf").exists());
    assert!(!d.path().join("a.pdf").exists());
    assert!(d.path().join("b.docx").exists());
}

#[test]
fn name_clash_never_overwrites() {
    let d = tempdir().unwrap();
    fs::create_dir(d.path().join("PDF")).unwrap();
    fs::write(d.path().join("PDF/a.pdf"), b"keep me").unwrap();
    touch(d.path(), "a.pdf", 1);
    let r = rule_pdf(d.path());
    let plan = plan(&r, &PlanOptions::default()).unwrap();
    apply(&plan[0], &r.folder).unwrap();
    assert_eq!(fs::read(d.path().join("PDF/a.pdf")).unwrap(), b"keep me");
    assert!(d.path().join("PDF/a (1).pdf").exists());
}

// Rule 3: name contains "Rogue" -> move to "Delete" sub-folder.
#[test]
fn rule3_rogue_to_delete_folder_ignores_case_and_loops() {
    let d = tempdir().unwrap();
    touch(d.path(), "my-ROGUE-file.txt", 1);
    touch(d.path(), "fine.txt", 1);
    let mut r = rule(
        d.path(),
        vec![Condition::Text { subject: TextSubject::Name, test: TextTest::Contains("Rogue".into()) }],
        Action::Move { destination: "Delete".into() },
    );
    r.recursive = true;
    let p = plan(&r, &PlanOptions::default()).unwrap();
    assert_eq!(names(&p), vec!["my-ROGUE-file.txt"]);
    apply(&p[0], &r.folder).unwrap();
    // second pass: file is already in the destination folder, so nothing to do
    assert!(plan(&r, &PlanOptions::default()).unwrap().is_empty());
}

#[test]
fn files_still_being_written_are_skipped() {
    let d = tempdir().unwrap();
    touch(d.path(), "fresh.pdf", 0); // modified just now
    touch(d.path(), "dl.pdf.crdownload", 5);
    let p = plan(&rule_pdf(d.path()), &PlanOptions::default()).unwrap();
    assert!(p.is_empty());
}

#[test]
fn empty_rule_matches_nothing_and_any_mode_works() {
    let d = tempdir().unwrap();
    touch(d.path(), "a.pdf", 1);
    touch(d.path(), "b.csv", 1);
    assert!(plan(&rule(d.path(), vec![], Action::Recycle), &PlanOptions::default()).unwrap().is_empty());
    let mut r = rule(
        d.path(),
        vec![
            Condition::Text { subject: TextSubject::Extension, test: TextTest::Is("pdf".into()) },
            Condition::Text { subject: TextSubject::Extension, test: TextTest::Is("csv".into()) },
        ],
        Action::Recycle,
    );
    r.match_mode = MatchMode::Any;
    assert_eq!(plan(&r, &PlanOptions::default()).unwrap().len(), 2);
}

#[test]
fn rename_template_and_size_and_regex() {
    let d = tempdir().unwrap();
    touch(d.path(), "report.txt", 1);
    let r = rule(
        d.path(),
        vec![
            Condition::Text { subject: TextSubject::Name, test: TextTest::Regex("^rep".into()) },
            Condition::Size { test: NumberTest::LessThan, value: 1.0, unit: SizeUnit::Kb },
        ],
        Action::Rename { template: "[YYYY]-[filename][ext]".into() },
    );
    let p = plan(&r, &PlanOptions::default()).unwrap();
    let out = apply(&p[0], &r.folder).unwrap();
    let Outcome::Renamed { to, .. } = out else { panic!() };
    assert!(to.file_name().unwrap().to_string_lossy().ends_with("-report.txt"));
}

#[test]
fn bad_regex_is_an_error_and_missing_folder_is_an_error() {
    let d = tempdir().unwrap();
    touch(d.path(), "a.txt", 1);
    let r = rule(
        d.path(),
        vec![Condition::Text { subject: TextSubject::Name, test: TextTest::Regex("(".into()) }],
        Action::Recycle,
    );
    assert!(matches!(plan(&r, &PlanOptions::default()), Err(Error::BadRegex(_))));
    let r2 = rule(&d.path().join("nope"), vec![], Action::Recycle);
    assert!(matches!(plan(&r2, &PlanOptions::default()), Err(Error::FolderMissing(_))));
}

#[test]
fn rules_round_trip_through_json() {
    let r = rule_old_csv(Path::new("C:/Users/me/Downloads"));
    let json = serde_json::to_string_pretty(&r).unwrap();
    assert_eq!(serde_json::from_str::<Rule>(&json).unwrap(), r);
}
