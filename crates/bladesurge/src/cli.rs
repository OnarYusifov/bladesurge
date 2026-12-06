//! The command line of the program.

/// What the program does.
#[derive(Debug, PartialEq, Eq)]
pub enum Command {
    /// Start the tray app.
    RunApp,
    /// Run the vault self-test and exit.
    VaultSelftest,
    /// Print the names of the saved accounts and exit.
    ListAccounts,
    /// Close Riot Client and save the active account under this name.
    SaveActive(String),
}

/// The usage line. The release program has no console, so the output of a
/// command shows only with `cargo run` (the debug program).
pub const USAGE: &str = "Usage: bladesurge [--vault-selftest | --list-accounts | --save-active <name>] (a command prints only in the debug program)";

/// Read the arguments (without the name of the program).
///
/// No argument starts the app. An unknown or an extra argument gives an error.
pub fn parse<I>(args: I) -> Result<Command, String>
where
    I: IntoIterator<Item = String>,
{
    let mut args = args.into_iter();
    let command = match args.next().as_deref() {
        None => return Ok(Command::RunApp),
        Some("--vault-selftest") => Command::VaultSelftest,
        Some("--list-accounts") => Command::ListAccounts,
        Some("--save-active") => match args.next() {
            // A name that starts with "-" is a mistake, for example a missing name.
            Some(name) if !name.starts_with('-') => Command::SaveActive(name),
            _ => return Err("--save-active".to_owned()),
        },
        Some(other) => return Err(other.to_owned()),
    };
    match args.next() {
        None => Ok(command),
        Some(extra) => Err(extra),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse_strs(args: &[&str]) -> Result<Command, String> {
        parse(args.iter().map(|arg| (*arg).to_owned()))
    }

    #[test]
    fn no_argument_runs_the_app() {
        assert_eq!(parse_strs(&[]), Ok(Command::RunApp));
    }

    #[test]
    fn vault_selftest_is_known() {
        assert_eq!(
            parse_strs(&["--vault-selftest"]),
            Ok(Command::VaultSelftest)
        );
    }

    #[test]
    fn list_accounts_is_known() {
        assert_eq!(parse_strs(&["--list-accounts"]), Ok(Command::ListAccounts));
    }

    #[test]
    fn list_accounts_takes_no_value() {
        assert_eq!(
            parse_strs(&["--list-accounts", "Main"]),
            Err("Main".to_owned())
        );
    }

    #[test]
    fn save_active_takes_one_name() {
        assert_eq!(
            parse_strs(&["--save-active", "Main#EUW"]),
            Ok(Command::SaveActive("Main#EUW".to_owned()))
        );
    }

    #[test]
    fn save_active_without_a_name_is_an_error() {
        assert_eq!(
            parse_strs(&["--save-active"]),
            Err("--save-active".to_owned())
        );
    }

    #[test]
    fn save_active_with_an_option_as_name_is_an_error() {
        assert!(parse_strs(&["--save-active", "--list-accounts"]).is_err());
        assert!(parse_strs(&["--save-active", "-x"]).is_err());
    }

    #[test]
    fn save_active_with_an_extra_argument_is_an_error() {
        assert_eq!(
            parse_strs(&["--save-active", "Main", "--more"]),
            Err("--more".to_owned())
        );
    }

    #[test]
    fn unknown_argument_is_an_error() {
        assert_eq!(
            parse_strs(&["--not-an-option"]),
            Err("--not-an-option".to_owned())
        );
    }

    #[test]
    fn extra_argument_is_an_error() {
        assert_eq!(
            parse_strs(&["--vault-selftest", "--more"]),
            Err("--more".to_owned())
        );
    }
}
