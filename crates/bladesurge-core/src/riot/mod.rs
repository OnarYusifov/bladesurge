//! The logic of Riot Client.
//!
//! This module holds all knowledge of the files, the lockfile, the local API
//! and the processes of Riot Client. It has no Windows call, no file call and
//! no HTTP call. The app implements the traits of the module. Tests use fakes.

pub mod api;
pub mod close;
pub mod config;
pub mod files;
pub mod identity;
pub mod launch;
pub mod lockfile;
pub mod process;
pub mod prompts;
pub mod restore;
pub mod save;
pub mod switch;

#[cfg(test)]
mod fakes;

#[cfg(test)]
mod switch_fakes;

#[cfg(test)]
mod switch_tests;

#[cfg(test)]
mod tests;
