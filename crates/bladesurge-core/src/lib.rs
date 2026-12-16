//! The logic of Bladesurge.
//!
//! This crate has no UI and no Windows calls. It will hold the vault format,
//! the session logic and the sequence of an account switch.
//! It reaches Windows, the files, the processes and the local API of Riot
//! Client only through traits. Tests use fakes for these traits.

#![forbid(unsafe_code)]

pub mod accounts;
pub mod riot;
pub mod vault;

/// The name of the app.
pub const APP_NAME: &str = "Bladesurge";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_name_is_bladesurge() {
        assert_eq!(APP_NAME, "Bladesurge");
    }
}
