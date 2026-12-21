use crate::rule::*;
use crate::Error;
use regex::RegexBuilder;
use std::fs::Metadata;
use std::path::Path;
use std::time::{Duration, SystemTime};

pub(crate) fn matches(
    rule: &Rule,
    path: &Path,
    meta: &Metadata,
    now: SystemTime,
) -> Result<bool, Error> {
    if rule.conditions.is_empty() {
        return Ok(false); // a rule with no conditions never matches (safety)
    }
    for c in &rule.conditions {
        let hit = check(c, path, meta, now)?;
        match rule.match_mode {
            MatchMode::All if !hit => return Ok(false),
            MatchMode::Any if hit => return Ok(true),
            _ => {}
        }
    }
    Ok(rule.match_mode == MatchMode::All)
}

fn check(c: &Condition, path: &Path, meta: &Metadata, now: SystemTime) -> Result<bool, Error> {
    Ok(match c {
        Condition::Text { subject, test } => {
            let text = match subject {
                TextSubject::Name => path.file_stem(),
                TextSubject::Extension => path.extension(),
            }
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_default();
            text_test(test, &text)?
        }
        Condition::Size { test, value, unit } => {
            let factor = match unit {
                SizeUnit::Bytes => 1.0,
                SizeUnit::Kb => 1024.0,
                SizeUnit::Mb => 1_048_576.0,
            };
            number_test(*test, meta.len() as f64, value * factor)
        }
        Condition::Modified { test, amount, unit } => {
            date_test(*test, meta.modified().ok(), *amount, *unit, now)
        }
        Condition::Created { test, amount, unit } => {
            date_test(*test, meta.created().ok(), *amount, *unit, now)
        }
    })
}

fn text_test(t: &TextTest, text: &str) -> Result<bool, Error> {
    // Windows file names ignore case, so every text test ignores case.
    let low = text.to_lowercase();
    let eq = |s: &String| s.to_lowercase() == low;
    let has = |s: &String| !s.is_empty() && low.contains(&s.to_lowercase());
    Ok(match t {
        TextTest::Is(s) => eq(s),
        TextTest::IsNot(s) => !eq(s),
        TextTest::Contains(s) => has(s),
        TextTest::DoesNotContain(s) => !has(s),
        TextTest::ContainsOneOf(v) => v.iter().any(has),
        TextTest::IsOneOf(v) => v.iter().any(eq),
        TextTest::IsNotOneOf(v) => !v.iter().any(eq),
        TextTest::Regex(p) => RegexBuilder::new(p)
            .case_insensitive(true)
            .build()?
            .is_match(text),
    })
}

fn number_test(t: NumberTest, actual: f64, wanted: f64) -> bool {
    match t {
        NumberTest::Is => actual == wanted,
        NumberTest::IsNot => actual != wanted,
        NumberTest::GreaterThan => actual > wanted,
        NumberTest::GreaterOrEqual => actual >= wanted,
        NumberTest::LessThan => actual < wanted,
        NumberTest::LessOrEqual => actual <= wanted,
    }
}

fn date_test(
    t: DateTest,
    when: Option<SystemTime>,
    amount: u64,
    unit: TimeUnit,
    now: SystemTime,
) -> bool {
    // If Windows gives no date, do not match. Safer than acting on a guess.
    let Some(when) = when else { return false };
    let limit = Duration::from_secs(amount.saturating_mul(unit.seconds()));
    let age = now.duration_since(when).unwrap_or(Duration::ZERO);
    match t {
        DateTest::InTheLast => age <= limit,
        DateTest::NotInTheLast => age > limit,
    }
}
