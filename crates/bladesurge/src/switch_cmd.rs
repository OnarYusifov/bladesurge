//! The command `--switch "<name>" lol|val`.
//!
//! The command closes Riot Client, restores the saved session of the account
//! and opens Riot Client at the game. This module is the console part. It prints the steps
//! and the questions, reads the answers, and turns the result into the final
//! text and the exit code. The wiring is in [`crate::switch_parts`].
//!
//! - A question needs an explicit `y`. Each other answer, an empty line and
//!   the end of the input mean no.
//! - During the wait for a game, the command prints the time that is left
//!   about every 15 seconds.
//! - From the step "closing the client" until the session is restored, the
//!   program ignores Ctrl+C and Ctrl+Break, because a stop between the file
//!   changes loses the rollback. After that, Ctrl+C works again.
//!
//! The output shows only in the debug program, because the release program
//! has no console. No text holds a PUUID, a token, a file content or a path.
//! The name of the account is the text that Onar typed.

use std::cell::{Cell, RefCell};
use std::io::{self, BufRead, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use bladesurge_core::riot::launch::{Game, SignInResult};
use bladesurge_core::riot::prompts::{Question, SwitchPrompts, WaitControl};
use bladesurge_core::riot::switch::{
    OutgoingSave, SwitchError, SwitchObserver, SwitchOutcome, SwitchStep,
};
use windows::Win32::System::Console::{CTRL_BREAK_EVENT, CTRL_C_EVENT, SetConsoleCtrlHandler};
use windows::core::BOOL;

use crate::config;
use crate::switch_parts::{RunError, run_switch};

// ---------------------------------------------------------------- texts

/// The text before the first step.
const START_TEXT: &str =
    "This command closes Riot Client and changes the account. Windows Hello asks for your gesture.";

/// The text for a step of the switch.
pub fn step_text(step: SwitchStep) -> &'static str {
    match step {
        SwitchStep::UnlockPrompt => "Windows Hello asks for your gesture now. Use it.",
        SwitchStep::ClosingClient => "The app closes Riot Client.",
        SwitchStep::RestoringSession => "The app restores the saved session.",
        SwitchStep::WaitingForSignIn => "The app starts Riot Client and waits for the sign-in.",
    }
}

/// The note when the program starts to ignore Ctrl+C. It shows one time.
const CTRL_NOTE: &str = "Ctrl+C does not work now. A stop now leaves the session files incomplete. The vault holds the saved sessions. Ctrl+C works again after the restore.";

/// The text when Ctrl+C was ignored and the program accepts it again.
const CTRL_PRESSED_NOTE: &str = "The app ignored Ctrl+C. Ctrl+C works again.";

/// The text of a question. It tells how to answer.
pub fn question_text(question: Question) -> &'static str {
    match question {
        Question::MatchOpen => {
            "A champion select or a match can be open. Close it and switch? Type y to continue. Each other answer cancels."
        }
        Question::SessionDead => {
            "Riot Client asks for a sign-in. The app removes the session in its file and does not save it. If Riot Client is only slow, wait and try again. Continue? Type y to continue. Each other answer cancels."
        }
        Question::SessionNotKept => {
            "The active account does not stay signed in. The app cannot save its session. Switch anyway? Type y to continue. Each other answer cancels."
        }
    }
}

/// The lines for the wait for a game. `first` is true for the first report.
pub fn wait_lines(left: Duration, first: bool) -> Vec<String> {
    let seconds = left.as_secs();
    let mut lines = Vec::new();
    if first {
        lines.push(
            "A game is open. Close the game. The switch continues after that. Ctrl+C cancels."
                .to_owned(),
        );
    }
    lines.push(format!(
        "Time left: {} min {} s.",
        seconds / 60,
        seconds % 60
    ));
    lines
}

/// The line for the result of the sign-in.
fn sign_in_line(result: SignInResult) -> &'static str {
    match result {
        SignInResult::SignedIn => {
            "Riot Client is signed in to the account. Press Play to start the game."
        }
        SignInResult::OtherAccount => "Riot Client is signed in to a different account.",
        SignInResult::DeadSession => {
            "The saved session is dead. Sign in by hand with \"Stay signed in\". Then save the account again."
        }
        SignInResult::NotKnown => "The app does not know the state. Look at Riot Client.",
    }
}

/// The line for the old account.
fn outgoing_line(outgoing: OutgoingSave) -> &'static str {
    match outgoing {
        OutgoingSave::NoActiveAccount => "No account was signed in. The app saved nothing.",
        OutgoingSave::Saved => "The old account is saved.",
        OutgoingSave::NotKept => "The old account is not saved. \"Stay signed in\" was off for it.",
        OutgoingSave::DeadSession => {
            "Riot Client did not accept the old session. The app removed it and did not save it. The vault did not change."
        }
        OutgoingSave::FileHadNoSession => {
            "The old account is not saved. The session file had no session. The old record stays."
        }
    }
}

/// The lines of the final text for a switch that ran to the end.
pub fn outcome_lines(outcome: &SwitchOutcome) -> Vec<&'static str> {
    let mut lines = vec![
        sign_in_line(outcome.sign_in),
        outgoing_line(outcome.outgoing),
    ];
    if outcome.forced_stop {
        lines.push("The app stopped a process by force.");
    }
    lines
}

/// The lines for an error. The error of an active account that is not in the
/// vault gets the way to add it.
pub fn error_lines(error: &RunError) -> Vec<String> {
    let mut lines = vec![error.to_string()];
    if matches!(error, RunError::Switch(SwitchError::ActiveNotInVault)) {
        lines.push("Use --save-active \"<name>\".".to_owned());
    }
    lines
}

/// The exit code: 0 only for a sign-in to the selected account.
pub fn exit_code(result: &Result<SwitchOutcome, RunError>) -> i32 {
    match result {
        Ok(outcome) if outcome.sign_in == SignInResult::SignedIn => 0,
        _ => 1,
    }
}

// ---------------------------------------------------------------- Ctrl+C

/// The guard is on: the handler takes Ctrl+C and Ctrl+Break.
static GUARD_ON: AtomicBool = AtomicBool::new(false);
/// A Ctrl+C or a Ctrl+Break came while the guard was on.
static PRESSED: AtomicBool = AtomicBool::new(false);

/// The handler of the console. It takes only Ctrl+C and Ctrl+Break, and only
/// while the guard is on. For each other case it gives false, so the next
/// handler (the default: end the program) runs.
extern "system" fn ctrl_handler(kind: u32) -> BOOL {
    if GUARD_ON.load(Ordering::SeqCst) && (kind == CTRL_C_EVENT || kind == CTRL_BREAK_EVENT) {
        PRESSED.store(true, Ordering::SeqCst);
        BOOL(1)
    } else {
        BOOL(0)
    }
}

/// While this value lives, the program ignores Ctrl+C and Ctrl+Break.
struct CtrlGuard;

impl CtrlGuard {
    fn engage() -> Self {
        PRESSED.store(false, Ordering::SeqCst);
        GUARD_ON.store(true, Ordering::SeqCst);
        // SAFETY: The handler is a function with the right type that lives for
        // the whole program. The call adds it to the list of this process.
        // An error only means that Ctrl+C keeps its default.
        let _ = unsafe { SetConsoleCtrlHandler(Some(ctrl_handler), true) };
        Self
    }

    /// Tell if a Ctrl+C or a Ctrl+Break came during the guard.
    fn was_pressed(&self) -> bool {
        PRESSED.load(Ordering::SeqCst)
    }
}

impl Drop for CtrlGuard {
    fn drop(&mut self) {
        GUARD_ON.store(false, Ordering::SeqCst);
        // SAFETY: The same handler that `engage` added. The call removes it.
        let _ = unsafe { SetConsoleCtrlHandler(Some(ctrl_handler), false) };
    }
}

// ---------------------------------------------------------------- prompts

/// The place that asks Onar on the console. It writes to `output` and reads
/// lines from `input`.
pub struct ConsolePrompts<R: BufRead, W: Write> {
    input: RefCell<R>,
    output: RefCell<W>,
    /// The time left at the last report of the wait.
    last_report: Cell<Option<Duration>>,
}

impl<R: BufRead, W: Write> ConsolePrompts<R, W> {
    /// Make prompts for an input and an output.
    pub fn new(input: R, output: W) -> Self {
        Self {
            input: RefCell::new(input),
            output: RefCell::new(output),
            last_report: Cell::new(None),
        }
    }

    fn say(&self, line: &str) {
        let mut output = self.output.borrow_mut();
        // A failed print does not stop the switch.
        let _ = writeln!(output, "{line}");
        let _ = output.flush();
    }
}

/// Tell if a line is the answer yes: `y`, with or without a capital letter.
/// The end of the input (no line) and each other text mean no.
pub fn is_yes(line: Option<&str>) -> bool {
    line.is_some_and(|line| line.trim().eq_ignore_ascii_case("y"))
}

impl<R: BufRead, W: Write> SwitchPrompts for ConsolePrompts<R, W> {
    fn wait_for_game(&self, left: Duration) -> WaitControl {
        let first = self.last_report.get().is_none();
        let due = self
            .last_report
            .get()
            .is_none_or(|last| last.saturating_sub(left) >= config::WAIT_REPORT_INTERVAL);
        if due {
            self.last_report.set(Some(left));
            for line in wait_lines(left, first) {
                self.say(&line);
            }
        }
        // Ctrl+C ends the program. Nothing changed until now.
        WaitControl::Continue
    }

    fn ask(&self, question: Question) -> bool {
        self.say(question_text(question));
        let mut line = String::new();
        let read = self.input.borrow_mut().read_line(&mut line);
        // An error and the end of the input mean no.
        is_yes(read.ok().filter(|count| *count > 0).map(|_| line.as_str()))
    }
}

// --------------------------------------------------------------- observer

/// The observer that prints each step, and turns the Ctrl+C guard on and off.
pub struct ConsoleObserver<W: Write> {
    output: RefCell<W>,
    guard: RefCell<Option<CtrlGuard>>,
}

impl<W: Write> ConsoleObserver<W> {
    /// Make an observer that prints to `output`.
    pub fn new(output: W) -> Self {
        Self {
            output: RefCell::new(output),
            guard: RefCell::new(None),
        }
    }

    fn say(&self, line: &str) {
        let mut output = self.output.borrow_mut();
        let _ = writeln!(output, "{line}");
        let _ = output.flush();
    }

    /// Turn the guard off. Tell if it took a Ctrl+C. Call it after the
    /// switch ends, on each path.
    pub fn release(&self) {
        if let Some(guard) = self.guard.borrow_mut().take() {
            let pressed = guard.was_pressed();
            drop(guard);
            if pressed {
                self.say(CTRL_PRESSED_NOTE);
            }
        }
    }
}

impl<W: Write> SwitchObserver for ConsoleObserver<W> {
    fn step(&self, step: SwitchStep) {
        self.say(step_text(step));
        match step {
            SwitchStep::ClosingClient => {
                let mut guard = self.guard.borrow_mut();
                if guard.is_none() {
                    *guard = Some(CtrlGuard::engage());
                    drop(guard);
                    self.say(CTRL_NOTE);
                }
            }
            // The session is restored and Riot Client starts. Ctrl+C works again.
            SwitchStep::WaitingForSignIn => self.release(),
            SwitchStep::UnlockPrompt | SwitchStep::RestoringSession => {}
        }
    }
}

impl<W: Write> Drop for ConsoleObserver<W> {
    fn drop(&mut self) {
        // A path that returns early must also turn the guard off.
        self.release();
    }
}

// ---------------------------------------------------------------- command

/// Run the command. Give the exit code of the program: 0 for a sign-in to
/// the selected account, 1 for each other result.
pub fn switch(name: &str, game: Game) -> i32 {
    let prompts = ConsolePrompts::new(io::stdin().lock(), io::stdout());
    let observer = ConsoleObserver::new(io::stdout());
    println!("{START_TEXT}");
    let result = run_switch(name, game, &prompts, &observer);
    observer.release();
    match &result {
        Ok(outcome) => {
            for line in outcome_lines(outcome) {
                println!("{line}");
            }
        }
        Err(error) => {
            for line in error_lines(error) {
                println!("{line}");
            }
        }
    }
    exit_code(&result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn prompts(input: &str) -> ConsolePrompts<Cursor<Vec<u8>>, Vec<u8>> {
        ConsolePrompts::new(Cursor::new(input.as_bytes().to_vec()), Vec::new())
    }

    fn written(prompts: &ConsolePrompts<Cursor<Vec<u8>>, Vec<u8>>) -> String {
        String::from_utf8(prompts.output.borrow().clone()).expect("utf8")
    }

    #[test]
    fn only_y_is_yes() {
        for line in ["y\n", "Y\n", "y\r\n", " y \n", "y"] {
            assert!(is_yes(Some(line)), "{line:?}");
        }
        for line in [
            "yes\n",
            "n\n",
            "N\n",
            "\n",
            "",
            " \n",
            "yy\n",
            "yes please\n",
            "1\n",
            "j\n",
        ] {
            assert!(!is_yes(Some(line)), "{line:?}");
        }
        assert!(!is_yes(None));
    }

    #[test]
    fn a_question_reads_one_line_and_needs_an_explicit_y() {
        for question in [Question::MatchOpen, Question::SessionNotKept] {
            assert!(prompts("y\n").ask(question));
            assert!(prompts("Y\n").ask(question));
            assert!(!prompts("n\n").ask(question));
            assert!(!prompts("\n").ask(question));
            assert!(!prompts("yes\n").ask(question));
            // The end of the input is no.
            assert!(!prompts("").ask(question));
        }
    }

    #[test]
    fn a_question_reads_only_its_own_line() {
        let prompts = prompts("y\nn\n");
        assert!(prompts.ask(Question::MatchOpen));
        assert!(!prompts.ask(Question::SessionNotKept));
        // The input is empty now: no.
        assert!(!prompts.ask(Question::MatchOpen));
    }

    #[test]
    fn the_input_that_fails_to_read_means_no() {
        struct Broken;
        impl io::Read for Broken {
            fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
                Err(io::Error::other("synthetic"))
            }
        }
        let prompts = ConsolePrompts::new(io::BufReader::new(Broken), Vec::new());
        assert!(!prompts.ask(Question::MatchOpen));
    }

    #[test]
    fn a_question_prints_its_text_with_the_way_to_answer() {
        let prompts = prompts("n\n");
        prompts.ask(Question::MatchOpen);
        let text = written(&prompts);
        assert!(text.contains("Close it and switch?"));
        assert!(text.contains("Type y to continue. Each other answer cancels."));
        let prompts2 = self::prompts("n\n");
        prompts2.ask(Question::SessionNotKept);
        assert!(written(&prompts2).contains("does not stay signed in"));
    }

    #[test]
    fn the_wait_prints_the_first_report_and_then_about_every_15_seconds() {
        let prompts = prompts("");
        let mut left = Duration::from_secs(180);
        let mut reports = 0;
        for _ in 0..=60 {
            let before = written(&prompts).lines().count();
            assert_eq!(prompts.wait_for_game(left), WaitControl::Continue);
            if written(&prompts).lines().count() > before {
                reports += 1;
            }
            left = left.saturating_sub(Duration::from_secs(1));
        }
        // The looks at 180, 165, 150, 135 and 120 seconds: five reports.
        assert_eq!(reports, 5);
        let text = written(&prompts);
        assert!(text.starts_with(
            "A game is open. Close the game. The switch continues after that. Ctrl+C cancels."
        ));
        assert!(text.contains("Time left: 3 min 0 s."));
        assert!(text.contains("Time left: 2 min 45 s."));
        assert!(text.contains("Time left: 2 min 0 s."));
        // The intro shows one time.
        assert_eq!(text.matches("A game is open.").count(), 1);
    }

    #[test]
    fn the_wait_never_cancels() {
        let prompts = prompts("");
        for left in [180, 0] {
            assert_eq!(
                prompts.wait_for_game(Duration::from_secs(left)),
                WaitControl::Continue
            );
        }
    }

    #[test]
    fn the_wait_line_shows_minutes_and_seconds() {
        assert_eq!(
            wait_lines(Duration::from_secs(75), false),
            vec!["Time left: 1 min 15 s."]
        );
        assert_eq!(
            wait_lines(Duration::from_secs(5), false),
            vec!["Time left: 0 min 5 s."]
        );
    }

    fn outcome(sign_in: SignInResult, outgoing: OutgoingSave, forced: bool) -> SwitchOutcome {
        SwitchOutcome {
            sign_in,
            outgoing,
            forced_stop: forced,
        }
    }

    #[test]
    fn each_result_has_its_text() {
        let cases = [
            (SignInResult::SignedIn, "signed in to the account"),
            (
                SignInResult::OtherAccount,
                "signed in to a different account",
            ),
            (
                SignInResult::DeadSession,
                "Sign in by hand with \"Stay signed in\". Then save the account again.",
            ),
            (SignInResult::NotKnown, "Look at Riot Client."),
        ];
        for (result, part) in cases {
            let lines = outcome_lines(&outcome(result, OutgoingSave::Saved, false));
            assert!(lines[0].contains(part), "{lines:?}");
        }
    }

    #[test]
    fn the_old_account_has_its_text() {
        let cases = [
            (OutgoingSave::Saved, "The old account is saved."),
            (OutgoingSave::NotKept, "\"Stay signed in\" was off"),
            (OutgoingSave::FileHadNoSession, "had no session"),
            (OutgoingSave::NoActiveAccount, "No account was signed in."),
        ];
        for (outgoing, part) in cases {
            let lines = outcome_lines(&outcome(SignInResult::SignedIn, outgoing, false));
            assert!(lines[1].contains(part), "{lines:?}");
        }
    }

    #[test]
    fn a_forced_stop_has_a_line() {
        let lines = outcome_lines(&outcome(SignInResult::SignedIn, OutgoingSave::Saved, true));
        assert_eq!(lines.len(), 3);
        assert_eq!(lines[2], "The app stopped a process by force.");
        let lines = outcome_lines(&outcome(SignInResult::SignedIn, OutgoingSave::Saved, false));
        assert_eq!(lines.len(), 2);
    }

    #[test]
    fn the_exit_code_is_0_only_for_a_sign_in_to_the_account() {
        for (result, code) in [
            (SignInResult::SignedIn, 0),
            (SignInResult::OtherAccount, 1),
            (SignInResult::DeadSession, 1),
            (SignInResult::NotKnown, 1),
        ] {
            for outgoing in [OutgoingSave::Saved, OutgoingSave::NotKept] {
                assert_eq!(exit_code(&Ok(outcome(result, outgoing, true))), code);
            }
        }
        assert_eq!(exit_code(&Err(RunError::NoLocalAppData)), 1);
        assert_eq!(exit_code(&Err(RunError::Switch(SwitchError::Cancelled))), 1);
    }

    #[test]
    fn an_active_account_that_is_not_in_the_vault_gets_the_way_to_add_it() {
        let lines = error_lines(&RunError::Switch(SwitchError::ActiveNotInVault));
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0], SwitchError::ActiveNotInVault.to_string());
        assert_eq!(lines[1], "Use --save-active \"<name>\".");
        // The core text stays neutral.
        assert!(!lines[0].contains("--save-active"));
        // Each other error has one line.
        assert_eq!(
            error_lines(&RunError::Switch(SwitchError::Cancelled)).len(),
            1
        );
        assert_eq!(error_lines(&RunError::NoLocalAppData).len(), 1);
    }

    #[test]
    fn the_ctrl_note_tells_that_the_session_files_stay_incomplete() {
        assert!(CTRL_NOTE.contains("leaves the session files incomplete"));
        assert!(CTRL_NOTE.contains("The vault holds the saved sessions."));
        assert!(!CTRL_NOTE.contains("loses the old session"));
    }

    #[test]
    fn the_dead_session_question_and_result_have_texts() {
        let question = question_text(Question::SessionDead);
        assert!(question.contains("removes the session in its file and does not save it"));
        assert!(question.contains("wait and try again"));
        assert!(prompts("y\n").ask(Question::SessionDead), "a y is yes");
        assert!(!prompts("\n").ask(Question::SessionDead));
        assert!(outgoing_line(OutgoingSave::DeadSession).contains("did not save it"));
    }

    #[test]
    fn each_step_has_a_text() {
        assert!(step_text(SwitchStep::UnlockPrompt).contains("Windows Hello"));
        assert!(step_text(SwitchStep::ClosingClient).contains("closes Riot Client"));
        assert!(step_text(SwitchStep::RestoringSession).contains("restores"));
        assert!(step_text(SwitchStep::WaitingForSignIn).contains("waits for the sign-in"));
    }

    /// The sentences of all fixed texts are short (a limit of 25 words; the
    /// questions are the longest).
    #[test]
    fn the_texts_have_short_sentences() {
        let mut texts: Vec<String> = vec![
            START_TEXT.to_owned(),
            CTRL_NOTE.to_owned(),
            CTRL_PRESSED_NOTE.to_owned(),
            question_text(Question::MatchOpen).to_owned(),
            question_text(Question::SessionNotKept).to_owned(),
            question_text(Question::SessionDead).to_owned(),
        ];
        for step in [
            SwitchStep::UnlockPrompt,
            SwitchStep::ClosingClient,
            SwitchStep::RestoringSession,
            SwitchStep::WaitingForSignIn,
        ] {
            texts.push(step_text(step).to_owned());
        }
        for result in [
            SignInResult::SignedIn,
            SignInResult::OtherAccount,
            SignInResult::DeadSession,
            SignInResult::NotKnown,
        ] {
            texts.push(sign_in_line(result).to_owned());
        }
        for outgoing in [
            OutgoingSave::Saved,
            OutgoingSave::NotKept,
            OutgoingSave::FileHadNoSession,
            OutgoingSave::NoActiveAccount,
            OutgoingSave::DeadSession,
        ] {
            texts.push(outgoing_line(outgoing).to_owned());
        }
        texts.extend(wait_lines(Duration::from_secs(61), true));
        for text in texts {
            for sentence in text.split(['.', '?']) {
                assert!(sentence.split_whitespace().count() <= 20, "{sentence:?}");
            }
        }
    }

    #[test]
    fn the_handler_takes_only_ctrl_c_and_ctrl_break_and_only_with_the_guard() {
        // This is the only test that changes the guard.
        assert_eq!(ctrl_handler(CTRL_C_EVENT), BOOL(0));
        assert_eq!(ctrl_handler(CTRL_BREAK_EVENT), BOOL(0));
        let observer = ConsoleObserver::new(Vec::new());
        // Before the close: Ctrl+C works as usual.
        observer.step(SwitchStep::UnlockPrompt);
        assert!(!GUARD_ON.load(Ordering::SeqCst));
        // From the close: the program ignores it.
        observer.step(SwitchStep::ClosingClient);
        assert!(GUARD_ON.load(Ordering::SeqCst));
        assert_eq!(ctrl_handler(CTRL_C_EVENT), BOOL(1));
        assert_eq!(ctrl_handler(CTRL_BREAK_EVENT), BOOL(1));
        // Another event (for example a close of the window) keeps its default.
        assert_eq!(ctrl_handler(2), BOOL(0));
        observer.step(SwitchStep::RestoringSession);
        assert!(GUARD_ON.load(Ordering::SeqCst));
        // After the restore: Ctrl+C works again, and the note tells the press.
        observer.step(SwitchStep::WaitingForSignIn);
        assert!(!GUARD_ON.load(Ordering::SeqCst));
        assert_eq!(ctrl_handler(CTRL_C_EVENT), BOOL(0));
        let text = String::from_utf8(observer.output.borrow().clone()).expect("utf8");
        assert_eq!(text.matches(CTRL_NOTE).count(), 1, "{text}");
        assert!(text.contains(CTRL_PRESSED_NOTE));
        assert!(text.contains("Windows Hello asks for your gesture now."));
        drop(observer);

        // A switch that fails between the close and the restore also turns the
        // guard off.
        let observer = ConsoleObserver::new(Vec::new());
        observer.step(SwitchStep::ClosingClient);
        assert!(GUARD_ON.load(Ordering::SeqCst));
        drop(observer);
        assert!(!GUARD_ON.load(Ordering::SeqCst));
    }
}
