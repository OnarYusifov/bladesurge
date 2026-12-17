//! A synthetic application. It has no network or user data access.
use std::{process, thread, time::Duration};

fn main() {
    match std::env::args().nth(1).as_deref() {
        Some("fail") => process::exit(42),
        Some("hang") => thread::sleep(Duration::from_secs(60)),
        _ => println!("{}", env!("FIXTURE_VERSION")),
    }
}
