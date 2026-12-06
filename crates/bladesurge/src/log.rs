//! A small log to the standard error output.

use std::sync::OnceLock;
use std::time::Instant;

/// Writes one line with the time since the first log line.
pub fn log(message: &str) {
    static START: OnceLock<Instant> = OnceLock::new();
    let elapsed = START.get_or_init(Instant::now).elapsed().as_millis();
    eprintln!("[bladesurge {elapsed:>6} ms] {message}");
}
