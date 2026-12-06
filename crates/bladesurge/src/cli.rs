//! The command line of the program.

/// What the program does.
#[derive(Debug, PartialEq, Eq)]
pub enum Command {
    /// Start the tray app.
    RunApp,
    /// Run the vault self-test and exit.
    VaultSelftest,
}

/// The usage line. The release program has no console, so the output of the
/// self-test shows only with `cargo run` (the debug program).
pub const USAGE: &str =
    "Usage: bladesurge [--vault-selftest] (the self-test prints only in the debug program)";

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
