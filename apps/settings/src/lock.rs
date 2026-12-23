//! How the lock screen opens: the lock PIN, kept by Larks and changed
//! through `larksd --lock-pin`.
//!
//! The PIN helper runs as the session's user and checks the account password,
//! or the current PIN, itself before it writes or removes the PIN. Secrets go
//! one per line on its input, never in its arguments, environment or logs;
//! its last output line is its answer, as JSON.
//!
//! Fingerprints need the PIN: Larks's lock screen leaves the reader off
//! without one, and the PIN opens the session that changes them.

use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};

/// Digits a lock PIN may have, as on Android (4 to 16); larksd holds the
/// same bounds.
pub const PIN_DIGITS: std::ops::RangeInclusive<usize> = 4..=16;

/// A PIN to set.
pub fn valid_pin(pin: &str) -> bool {
    PIN_DIGITS.contains(&pin.len()) && pin.bytes().all(|b| b.is_ascii_digit())
}

/// A PIN as one already set may be.
pub fn may_be_pin(pin: &str) -> bool {
    valid_pin(pin)
}

/// What the helper made of a change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Saved,
    Cleared,
    WrongPassword,
    WrongPin,
    InvalidPin,
    /// The helper did not run, or said nothing it should.
    Failed,
}

/// The PIN's length, 0 when the lock screen asks for the password; None
/// when the helper does not answer.
pub fn pin_length() -> Option<u32> {
    let answer = run(&["status"])?;
    (answer["event"] == "status").then(|| answer["length"].as_u64().unwrap_or(0) as u32)
}

/// Sets the PIN, once `password` is the account's: the first PIN, or one
/// forgotten.
pub fn set_pin(password: &str, pin: &str) -> Outcome {
    if !valid_pin(pin) {
        return Outcome::InvalidPin;
    }
    outcome(run(&["set", password, pin]))
}

/// Changes the PIN, once `current` is it.
pub fn change_pin(current: &str, pin: &str) -> Outcome {
    if !valid_pin(pin) {
        return Outcome::InvalidPin;
    }
    outcome(run(&["change", current, pin]))
}

/// Whether a PIN is the lock's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Checked {
    Right,
    Wrong,
    /// Too many wrong ones: none is taken for these seconds.
    Wait(u32),
    /// The helper did not run, or said nothing it should.
    Failed,
}

/// Checks `pin`, with the lock's own limit on wrong tries.
pub fn check_pin(pin: &str) -> Checked {
    // Never the PIN, and not worth one of the tries.
    if !may_be_pin(pin) {
        return Checked::Wrong;
    }
    checked(run(&["check", pin]))
}

fn checked(answer: Option<serde_json::Value>) -> Checked {
    let Some(answer) = answer else {
        return Checked::Failed;
    };
    match answer["event"].as_str() {
        Some("confirmed") => Checked::Right,
        Some("wrong-pin") => Checked::Wrong,
        Some("rate-limited") => {
            let wait = answer["retry_ms"].as_u64().unwrap_or(0);
            Checked::Wait(wait.div_ceil(1000).max(1) as u32)
        }
        _ => Checked::Failed,
    }
}

/// Removes the PIN, so the lock screen asks for the password.
pub fn clear_pin(password: &str) -> Outcome {
    outcome(run(&["clear", password]))
}

fn outcome(answer: Option<serde_json::Value>) -> Outcome {
    match answer.as_ref().and_then(|answer| answer["event"].as_str()) {
        Some("saved") => Outcome::Saved,
        Some("cleared") => Outcome::Cleared,
        Some("authentication-failed") => Outcome::WrongPassword,
        Some("wrong-pin") => Outcome::WrongPin,
        Some("invalid-pin") => Outcome::InvalidPin,
        _ => Outcome::Failed,
    }
}

/// Runs the helper with `lines` on its input. The compositor that started
/// Settings names itself in `LARKS_COMPOSITOR_BINARY`, so the helper
/// speaks its protocol; else the first `larksd` on PATH.
fn run(lines: &[&str]) -> Option<serde_json::Value> {
    if lines
        .iter()
        .any(|line| line.contains(['\n', '\r', '\0']) || line.is_empty())
    {
        return None;
    }
    let binary = std::env::var_os("LARKS_COMPOSITOR_BINARY")
        .filter(|binary| !binary.is_empty())
        .unwrap_or_else(|| "larksd".into());
    let mut helper = Command::new(binary)
        .arg("--lock-pin")
        .env("LC_ALL", "C")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|error| eprintln!("settings: starting the lock PIN helper: {error}"))
        .ok()?;
    let mut input = helper.stdin.take()?;
    for line in lines {
        writeln!(input, "{line}").ok()?;
    }
    drop(input);
    let last = BufReader::new(helper.stdout.take()?)
        .lines()
        .map_while(Result::ok)
        .last();
    let _ = helper.wait();
    serde_json::from_str(&last?).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pins_have_android_lengths() {
        assert!(valid_pin("482916"));
        assert!(valid_pin("1234"));
        assert!(valid_pin("1234567890123456"));
        assert!(!valid_pin("123"));
        assert!(!valid_pin("12345678901234567"));
        assert!(!valid_pin("48a916"));
        assert!(may_be_pin("1234"));
        assert!(may_be_pin("123456789012"));
        assert!(!may_be_pin("123"));
    }

    #[test]
    fn only_a_confirmed_pin_is_right() {
        let said = |answer| checked(Some(answer));
        assert_eq!(said(serde_json::json!({"event": "confirmed"})), Checked::Right);
        assert_eq!(said(serde_json::json!({"event": "wrong-pin"})), Checked::Wrong);
        let wait = serde_json::json!({"event": "rate-limited", "retry_ms": 29_001});
        assert_eq!(said(wait), Checked::Wait(30));
        assert_eq!(said(serde_json::json!({"event": "status"})), Checked::Failed);
        assert_eq!(said(serde_json::json!({})), Checked::Failed);
        assert_eq!(checked(None), Checked::Failed);
        assert_eq!(check_pin("12"), Checked::Wrong);
    }

    /// Reads the PIN length on a phone: `cargo test -- --ignored
    /// --nocapture reads_the_lock`, as the session's user.
    #[test]
    #[ignore]
    fn reads_the_lock() {
        println!("PIN length {:?}", pin_length());
    }
}
