use super::*;
use serde_json::json;

fn date(y: i32, m: u8, d: u8) -> Date {
    Date::from_calendar_date(y, m.try_into().unwrap(), d).unwrap()
}

#[test]
fn provider_tokens_are_not_double_counted_or_inferred() {
    let mut value = json!({"usage":{
        "prompt_tokens":30,"completion_tokens":18,"total_tokens":48,
        "prompt_cache_hit_tokens":12,"prompt_cache_miss_tokens":18,
        "completion_tokens_details":{"reasoning_tokens":9,"safety_tokens":5}
    }});
    let tokens = Some(Tokens {
        input: 30,
        output: 18,
    });
    assert_eq!(Tokens::deepseek(&value), tokens);
    value["usage"]["total_tokens"] = json!(99);
    assert_eq!(Tokens::deepseek(&value), None);
    value["usage"]["total_tokens"] = Value::Null;
    assert_eq!(Tokens::deepseek(&value), None);
    value["usage"]["prompt_tokens"] = json!(u64::MAX);
    value["usage"]["total_tokens"] = json!(1);
    assert_eq!(Tokens::deepseek(&value), None);
    assert_eq!(
        Tokens::ollama(&json!({"prompt_eval_count":30,"eval_count":18})),
        tokens
    );
    assert_eq!(Tokens::ollama(&json!({"prompt_eval_count":30})), None);
    assert_eq!(
        Tokens::ollama(&json!({"prompt_eval_count":30,"eval_count":-1})),
        None
    );
}

#[test]
fn seven_local_dates_and_lifetime_counts_are_independent() {
    let mut ledger = Ledger::default();
    let day = date(2028, 3, 2);
    let count = Answer::new(
        "ok".into(),
        Outcome::Success,
        Some(Tokens {
            input: 4,
            output: 2,
        }),
    )
    .count
    .unwrap();
    for n in (0..10).rev() {
        ledger.record_day(Provider::Deepseek, count, day - time::Duration::days(n));
    }
    let usage = &ledger.data.deepseek;
    assert_eq!((usage.total.total, usage.total.success), (60, 10));
    assert_eq!(usage.days.len(), 7);
    assert_eq!(usage.days[0].date, "2028-03-02");
    assert_eq!(usage.days[2].date, "2028-02-29");
    assert_eq!(usage.days[6].date, "2028-02-25");
    assert!(usage.days.iter().all(|d| d.count == count));
    let tomorrow = week(usage, day.next_day().unwrap());
    assert_eq!(tomorrow.days[0].count, Count::default());
    assert_eq!(tomorrow.days[1].count, count);
    assert_eq!(tomorrow.total, usage.total);
    let future = week(usage, date(2030, 1, 1));
    assert_eq!(future.days[1].date, "2029-12-31");
    assert!(future.days.iter().all(|d| d.count == Count::default()));
    assert_eq!(future.total, usage.total);
    assert_eq!(ledger.data.ollama.total, Count::default());
}

#[test]
fn malformed_history_is_preserved_and_reported() {
    let dir = std::env::temp_dir().join(format!("campfire-ledger-test-{}", std::process::id()));
    let file = dir.join("model-usage-v1.json");
    fs::create_dir_all(&dir).unwrap();
    fs::write(&file, b"damaged").unwrap();
    let mut ledger = Ledger::default();
    ledger.attach(&dir);
    ledger.record(
        Provider::Ollama,
        &Answer::new("ok".into(), Outcome::Success, None),
    );
    assert!(ledger.report().save_error);
    assert_eq!(ledger.report().ollama.total.unknown, 1);
    assert_eq!(fs::read(&file).unwrap(), b"damaged");
    fs::remove_file(&file).unwrap();
    fs::remove_dir(&dir).unwrap();
}
