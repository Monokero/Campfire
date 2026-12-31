//! Only per-provider aggregate counters leave this module. Never persist response
//! bodies, request IDs, credentials, timestamps, character names or model prompts.
use super::write_json;
use campfire_protocol::model::{Count, Day, Report, Usage};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
};
use time::Date;

#[cfg(windows)]
pub(crate) fn today() -> Date {
    // Calendar arithmetic, not 24-hour subtraction across daylight-saving changes.
    // SAFETY: GetLocalTime has no caller-owned pointers or handles.
    let t = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    Date::from_calendar_date(
        t.wYear.into(),
        (t.wMonth as u8).try_into().unwrap(),
        t.wDay as u8,
    )
    .expect("Windows local date")
}
#[cfg(not(windows))]
fn today() -> Date {
    time::OffsetDateTime::now_utc().date()
}

pub enum Provider {
    Deepseek,
    Ollama,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tokens {
    input: u64,
    output: u64,
}
impl Tokens {
    pub fn deepseek(json: &Value) -> Option<Self> {
        let usage = &json["usage"];
        let input = usage["prompt_tokens"].as_u64()?;
        let output = usage["completion_tokens"].as_u64()?;
        let total = usage["total_tokens"].as_u64()?;
        // Cache hits, misses, reasoning and safety tokens are subdivisions, not extras.
        (input.checked_add(output)? == total && total < (1 << 53)).then_some(Self { input, output })
    }
    pub fn ollama(json: &Value) -> Option<Self> {
        let input = json["prompt_eval_count"].as_u64()?;
        let output = json["eval_count"].as_u64()?;
        (input.checked_add(output)? < (1 << 53)).then_some(Self { input, output })
    }
}

#[derive(Clone, Copy)]
pub enum Outcome {
    Success,
    Failed,
    Incomplete,
}

pub struct Answer {
    pub text: String,
    // No entry at all for local busy messages and other non-requests.
    count: Option<Count>,
}
impl From<&str> for Answer {
    fn from(text: &str) -> Self {
        Self {
            text: text.into(),
            count: None,
        }
    }
}
impl Answer {
    pub fn complete(&self) -> bool {
        self.count.is_some_and(|count| count.success == 1)
    }
    pub fn new(text: String, outcome: Outcome, tokens: Option<Tokens>) -> Self {
        let ok = matches!(outcome, Outcome::Success);
        let mut count = Count {
            success: ok.into(),
            failed: (!ok).into(),
            unknown: (ok && tokens.is_none()).into(),
            incomplete: matches!(outcome, Outcome::Incomplete).into(),
            missing: tokens.is_none().into(),
            ..Count::default()
        };
        if let Some(Tokens { input, output }) = tokens {
            count.input = input;
            count.output = output;
            count.total = input + output;
        }
        Self {
            text,
            count: Some(count),
        }
    }
}

#[derive(Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Data {
    deepseek: Usage,
    ollama: Usage,
}

#[derive(Default)]
pub struct Ledger {
    data: Data,
    file: Option<PathBuf>,
    save_error: bool,
}

fn week(usage: &Usage, mut date: Date) -> Usage {
    let mut days = Vec::with_capacity(7);
    for _ in 0..7 {
        let label = date.to_string();
        let count = usage
            .days
            .iter()
            .find(|d| d.date == label)
            .map(|d| d.count)
            .unwrap_or_default();
        days.push(Day { date: label, count });
        date = date.previous_day().unwrap();
    }
    Usage {
        total: usage.total,
        days,
    }
}

fn valid(c: &Count) -> bool {
    c.input.checked_add(c.output) == Some(c.total)
        && c.unknown <= c.success
        && c.incomplete <= c.failed
        && c.missing >= c.unknown
        && c.missing - c.unknown <= c.failed
        && c.total < 1 << 53
        && c.success < 1 << 53
        && c.failed < 1 << 53
}

fn add(sum: &mut Count, c: Count) {
    sum.success += c.success;
    sum.failed += c.failed;
    sum.unknown += c.unknown;
    sum.incomplete += c.incomplete;
    sum.missing += c.missing;
    sum.input += c.input;
    sum.output += c.output;
    sum.total += c.total;
}

impl Ledger {
    pub fn attach(&mut self, dir: &Path) {
        let file = dir.join("model-usage-v1.json");
        match fs::File::open(&file) {
            Ok(input) => {
                let valid_data = |u: &Usage| {
                    u.days.len() <= 7 && valid(&u.total) && u.days.iter().all(|d| valid(&d.count))
                };
                match serde_json::from_reader::<_, Data>(input.take(32768)) {
                    Ok(data) if valid_data(&data.deepseek) && valid_data(&data.ollama) => {
                        self.data = data
                    }
                    _ => {
                        // Never overwrite a damaged history with an apparently complete zero.
                        self.save_error = true;
                        return;
                    }
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(_) => {
                self.save_error = true;
                return;
            }
        }
        self.file = Some(file);
    }
    pub fn record(&mut self, provider: Provider, answer: &Answer) {
        if let Some(count) = answer.count {
            self.record_day(provider, count, today());
        }
    }
    fn record_day(&mut self, provider: Provider, count: Count, date: Date) {
        self.data.deepseek = week(&self.data.deepseek, date);
        self.data.ollama = week(&self.data.ollama, date);
        let usage = match provider {
            Provider::Deepseek => &mut self.data.deepseek,
            Provider::Ollama => &mut self.data.ollama,
        };
        add(&mut usage.total, count);
        add(&mut usage.days[0].count, count);
        if let Some(file) = self.file.as_ref() {
            self.save_error = write_json(file, &self.data).is_err();
        }
    }
    pub fn report(&self) -> Report {
        let date = today();
        Report {
            deepseek: week(&self.data.deepseek, date),
            ollama: week(&self.data.ollama, date),
            save_error: self.save_error,
        }
    }
}

#[cfg(test)]
mod tests;
