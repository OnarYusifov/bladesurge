//! The command line of the program.

use bladesurge_core::riot::launch::Game;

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
    /// Switch to the saved account with this name and open Riot Client at the game.
    Switch(String, Game),
    /// Open the popup with synthetic accounts. Only for the debug program.
    #[cfg(debug_assertions)]
    PopupPreview(String),
}

/// The usage line. The release program has no console, so the output of a
/// command shows only with `cargo run` (the debug program).
pub const USAGE: &str = "Usage: bladesurge [--vault-selftest | --list-accounts | --save-active <name> | --switch <name> lol|val] (a command prints only in the debug program)";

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
        Some("--switch") => {
            let name = match args.next() {
                Some(name) if !name.starts_with('-') => name,
                _ => return Err("--switch".to_owned()),
            };
            let game = match args.next() {
                Some(game) => parse_game(&game).ok_or(game)?,
                None => return Err("--switch".to_owned()),
            };
            Command::Switch(name, game)
        }
        #[cfg(debug_assertions)]
        Some("--popup-preview") => match args.next() {
            Some(screen) => Command::PopupPreview(screen),
            None => return Err("--popup-preview".to_owned()),
        },
        Some(other) => return Err(other.to_owned()),
    };
    match args.next() {
        None => Ok(command),
        Some(extra) => Err(extra),
    }
}

/// Read the game of the command: `lol` or `val`. The case does not matter.
fn parse_game(text: &str) -> Option<Game> {
    if text.eq_ignore_ascii_case("lol") {
        Some(Game::Lol)
    } else if text.eq_ignore_ascii_case("val") {
        Some(Game::Valorant)
    } else {
        None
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

    #[test]
    fn switch_takes_a_name_and_a_game() {
        assert_eq!(
            parse_strs(&["--switch", "Main#EUW", "lol"]),
            Ok(Command::Switch("Main#EUW".to_owned(), Game::Lol))
        );
        assert_eq!(
            parse_strs(&["--switch", "Alt#EUW", "val"]),
            Ok(Command::Switch("Alt#EUW".to_owned(), Game::Valorant))
        );
    }

    #[test]
    fn the_case_of_the_game_does_not_matter() {
        for (text, game) in [
            ("LOL", Game::Lol),
            ("Lol", Game::Lol),
            ("VAL", Game::Valorant),
            ("vAl", Game::Valorant),
        ] {
            assert_eq!(
                parse_strs(&["--switch", "Main", text]),
                Ok(Command::Switch("Main".to_owned(), game)),
                "{text}"
            );
        }
    }

    #[test]
    fn the_name_keeps_its_case_and_its_spaces() {
        assert_eq!(
            parse_strs(&["--switch", "My Main#EUW", "lol"]),
            Ok(Command::Switch("My Main#EUW".to_owned(), Game::Lol))
        );
    }

    #[test]
    fn switch_without_a_name_or_a_game_is_an_error() {
        assert_eq!(parse_strs(&["--switch"]), Err("--switch".to_owned()));
        assert_eq!(
            parse_strs(&["--switch", "Main"]),
            Err("--switch".to_owned())
        );
    }

    #[test]
    fn switch_with_a_wrong_game_is_an_error() {
        for game in ["", "lo", "lols", "valorant", "league", "1"] {
            assert_eq!(
                parse_strs(&["--switch", "Main", game]),
                Err(game.to_owned()),
                "{game:?}"
            );
        }
    }

    #[test]
    fn switch_with_an_option_as_name_is_an_error() {
        assert!(parse_strs(&["--switch", "--list-accounts", "lol"]).is_err());
        assert!(parse_strs(&["--switch", "-x", "lol"]).is_err());
        // The game in the place of the name leaves the game missing.
        assert!(parse_strs(&["--switch", "lol"]).is_err());
    }

    #[test]
    fn switch_with_an_extra_argument_is_an_error() {
        assert_eq!(
            parse_strs(&["--switch", "Main", "lol", "extra"]),
            Err("extra".to_owned())
        );
    }

    #[test]
    fn the_usage_names_the_switch_command() {
        assert!(USAGE.contains("--switch <name> lol|val"));
    }
}
