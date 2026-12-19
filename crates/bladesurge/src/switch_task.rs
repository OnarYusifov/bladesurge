//! The bridge between the popup and the switch.
//!
//! A switch blocks, so it runs on its own thread. The steps, the questions
//! and the end go to the popup as [`SwitchEvent`]s. The answers come back
//! through the [`SwitchTask`]. The [`QuitGate`] stops a quit of the app while
//! the session files change.

use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::Duration;

use bladesurge_core::riot::api::Puuid;
use bladesurge_core::riot::prompts::{Question, SwitchPrompts, WaitControl};
use bladesurge_core::riot::switch::{SwitchObserver, SwitchOutcome, SwitchStep};
use futures::channel::mpsc::UnboundedSender;

use crate::popup_model::{SwitchEnd, SwitchEvent, Target, WorkEnd};
use crate::switch_parts::RunError;
use crate::work::{Work, WorkError, WorkResult, WorkStep};

/// The state of the [`QuitGate`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum GateState {
    /// The app can quit.
    #[default]
    Free,
    /// Riot Client closes or the session files change. The app cannot quit.
    Critical,
    /// The app quits. No switch can become critical.
    Quitting,
}

/// Decides between a quit of the app and the critical part of a switch. The
/// one that comes first wins.
#[derive(Debug, Default)]
pub struct QuitGate(Mutex<GateState>);

impl QuitGate {
    fn change<T>(&self, change: impl FnOnce(&mut GateState) -> T) -> T {
        change(&mut self.0.lock().unwrap_or_else(PoisonError::into_inner))
    }

    /// Ask for a quit. A true closes the gate: no switch becomes critical
    /// after that.
    pub fn try_quit(&self) -> bool {
        self.change(|state| {
            if *state == GateState::Critical {
                return false;
            }
            *state = GateState::Quitting;
            true
        })
    }

    /// Start the critical part. A false means that the app quits.
    fn enter(&self) -> bool {
        self.change(|state| {
            if *state == GateState::Quitting {
                return false;
            }
            *state = GateState::Critical;
            true
        })
    }

    /// Start or end the critical part. When the app quits, a start of the
    /// critical part unwinds the thread.
    fn mark(&self, is_critical: bool) {
        if !is_critical {
            self.leave();
        } else if !self.enter() {
            // The app quits now, and nothing changed. The unwind erases the
            // key and the sessions of the open vault. It prints nothing, and
            // `spawn` catches it.
            resume_unwind(Box::new(AppQuits));
        }
    }

    /// End the critical part.
    fn leave(&self) {
        self.change(|state| {
            if *state == GateState::Critical {
                *state = GateState::Free;
            }
        });
    }
}

/// The popup side of a switch that runs.
#[derive(Debug)]
pub struct SwitchTask {
    answers: Sender<bool>,
    cancelled: Arc<AtomicBool>,
}

impl SwitchTask {
    /// Answer "yes" to the question that is open.
    pub fn confirm(&self) {
        let _ = self.answers.send(true);
    }

    /// Cancel the question or the wait that is open.
    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::SeqCst);
        let _ = self.answers.send(false);
    }
}

/// The switch side: it sends the questions and waits for the answers.
struct TaskPrompts<C> {
    events: UnboundedSender<SwitchEvent>,
    answers: Receiver<bool>,
    cancelled: Arc<AtomicBool>,
    /// The account of the dead record of this switch, if the user selected
    /// "Sign in" for it.
    dead_owner: Option<Arc<Puuid>>,
    /// Tells if the main session file names the account of the argument.
    owns: C,
}

impl<C: Fn(&Puuid) -> bool> SwitchPrompts for TaskPrompts<C> {
    fn wait_for_game(&self, left: Duration) -> WaitControl {
        let sent = self.events.unbounded_send(SwitchEvent::Wait(left));
        if sent.is_err() || self.cancelled.load(Ordering::SeqCst) {
            WaitControl::Cancel
        } else {
            WaitControl::Continue
        }
    }

    /// Wait for the answer. No popup, no answer and a cancel mean "no".
    ///
    /// The question "Riot Client asks for a sign-in" has no use when the
    /// user selected "Sign in" for the dead account, and the main session
    /// file still holds the session of that same account. Then the answer is
    /// "yes" and the popup shows no question. In each other case the user
    /// answers.
    fn ask(&self, question: Question) -> bool {
        if self.cancelled.load(Ordering::SeqCst) {
            return false;
        }
        if question == Question::SessionDead
            && self
                .dead_owner
                .as_deref()
                .is_some_and(|owner| (self.owns)(owner))
        {
            return true;
        }
        if self
            .events
            .unbounded_send(SwitchEvent::Ask(question))
            .is_err()
        {
            return false;
        }
        self.answers.recv().unwrap_or(false)
    }

    fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::SeqCst)
    }
}

/// The reason of the unwind that ends a switch when the app quits.
struct AppQuits;

/// The switch side: it sends the steps and holds the gate.
struct TaskObserver {
    events: UnboundedSender<SwitchEvent>,
    gate: Arc<QuitGate>,
}

impl SwitchObserver for TaskObserver {
    fn expired(
        &self,
        id: bladesurge_core::vault::AccountId,
        expected: bladesurge_core::riot::api::Puuid,
    ) {
        let _ = self
            .events
            .unbounded_send(SwitchEvent::Expired(crate::work::Expired {
                id,
                expected: Arc::new(expected),
            }));
    }

    fn step(&self, step: SwitchStep) {
        self.gate.mark(matches!(
            step,
            SwitchStep::ClosingClient | SwitchStep::RestoringSession
        ));
        let _ = self.events.unbounded_send(SwitchEvent::Step(step));
    }
}

/// Start a switch on its own thread. `run` is the real switch or a fake one.
/// The last event is always `End`, also after a panic.
///
/// `dead_owner` is the account of the dead record, when the user selected
/// "Sign in" for it. `owns` tells if the main session file names an account.
pub fn start<F, C>(
    target: Target,
    dead_owner: Option<Arc<Puuid>>,
    owns: C,
    gate: Arc<QuitGate>,
    events: UnboundedSender<SwitchEvent>,
    run: F,
) -> SwitchTask
where
    C: Fn(&Puuid) -> bool + Send + 'static,
    F: FnOnce(&Target, &dyn SwitchPrompts, &dyn SwitchObserver) -> Result<SwitchOutcome, RunError>
        + Send
        + 'static,
{
    let (answers, receiver) = channel();
    let cancelled = Arc::new(AtomicBool::new(false));
    let prompts = TaskPrompts {
        events: events.clone(),
        answers: receiver,
        cancelled: Arc::clone(&cancelled),
        dead_owner,
        owns,
    };
    let observer = TaskObserver {
        events: events.clone(),
        gate: Arc::clone(&gate),
    };
    let body = move || {
        SwitchEvent::End(match run(&target, &prompts, &observer) {
            Ok(outcome) => SwitchEnd::Finished(outcome),
            Err(error) => SwitchEnd::Failed(error),
        })
    };
    spawn(gate, events, body, SwitchEvent::End(SwitchEnd::Crashed));
    SwitchTask { answers, cancelled }
}

/// Start a change of the account list on its own thread. The last event is
/// always `WorkEnd`, also after a panic.
pub fn start_work<F>(work: Work, gate: Arc<QuitGate>, events: UnboundedSender<SwitchEvent>, run: F)
where
    F: FnOnce(&Work, &dyn Fn(WorkStep)) -> Result<WorkResult, WorkError> + Send + 'static,
{
    let (step_gate, step_events) = (Arc::clone(&gate), events.clone());
    let body = move || {
        let step = |step: WorkStep| {
            step_gate.mark(step.is_critical());
            let _ = step_events.unbounded_send(SwitchEvent::WorkStep(step));
        };
        SwitchEvent::WorkEnd(match run(&work, &step) {
            Ok(result) => WorkEnd::Finished(result),
            Err(error) => WorkEnd::Failed(error),
        })
    };
    spawn(gate, events, body, SwitchEvent::WorkEnd(WorkEnd::Crashed));
}

/// Run `body` on a thread and send its event. A panic sends `crashed`.
fn spawn(
    gate: Arc<QuitGate>,
    events: UnboundedSender<SwitchEvent>,
    body: impl FnOnce() -> SwitchEvent + Send + 'static,
    crashed: SwitchEvent,
) {
    let (last, crashed_too) = (events.clone(), crashed.clone());
    let spawned = thread::Builder::new()
        .name("switch".to_owned())
        .spawn(move || {
            let end = catch_unwind(AssertUnwindSafe(body)).unwrap_or(crashed);
            gate.leave();
            let _ = events.unbounded_send(end);
        });
    if spawned.is_err() {
        let _ = last.unbounded_send(crashed_too);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bladesurge_core::riot::launch::{Game, SignInResult};
    use bladesurge_core::riot::switch::{OutgoingSave, SwitchError};
    use futures::StreamExt;
    use futures::channel::mpsc::{UnboundedReceiver, unbounded};
    use futures::executor::block_on;

    const GOOD: SwitchOutcome = SwitchOutcome {
        sign_in: SignInResult::SignedIn,
        outgoing: OutgoingSave::Saved,
        forced_stop: false,
    };

    fn target() -> Target {
        Target {
            account: "Smurf#TR".to_owned(),
            game: Game::Lol,
        }
    }

    /// A check that finds no owner in the session file.
    fn never(_: &Puuid) -> bool {
        false
    }

    fn owner() -> Option<Arc<Puuid>> {
        Some(Arc::new(Puuid::parse("synthetic-puuid").expect("a PUUID")))
    }

    /// A switch that asks one question and gives the answer as its result.
    fn ask_question(
        question: Question,
    ) -> impl FnOnce(&Target, &dyn SwitchPrompts, &dyn SwitchObserver) -> Result<SwitchOutcome, RunError>
    {
        move |_, prompts, _| {
            if prompts.ask(question) {
                Ok(GOOD)
            } else {
                Err(RunError::Switch(SwitchError::Declined))
            }
        }
    }

    #[test]
    fn a_dead_question_with_an_owner_in_the_file_gets_yes_and_no_event() {
        let (sender, mut events) = unbounded();
        let _task = start(
            target(),
            owner(),
            |puuid: &Puuid| puuid.expose() == "synthetic-puuid",
            Arc::default(),
            sender,
            ask_question(Question::SessionDead),
        );
        assert_eq!(
            next(&mut events),
            SwitchEvent::End(SwitchEnd::Finished(GOOD))
        );
    }

    #[test]
    fn a_dead_question_with_another_owner_in_the_file_goes_to_the_user() {
        for yes in [true, false] {
            let (sender, mut events) = unbounded();
            let task = start(
                target(),
                owner(),
                never,
                Arc::default(),
                sender,
                ask_question(Question::SessionDead),
            );
            assert_eq!(next(&mut events), SwitchEvent::Ask(Question::SessionDead));
            if yes {
                task.confirm();
                assert_eq!(
                    next(&mut events),
                    SwitchEvent::End(SwitchEnd::Finished(GOOD))
                );
            } else {
                task.cancel();
                assert!(matches!(
                    next(&mut events),
                    SwitchEvent::End(SwitchEnd::Failed(_))
                ));
            }
        }
    }

    #[test]
    fn a_dead_question_with_no_dead_owner_goes_to_the_user() {
        let (sender, mut events) = unbounded();
        let _task = start(
            target(),
            None,
            |_: &Puuid| true,
            Arc::default(),
            sender,
            ask_question(Question::SessionDead),
        );
        assert_eq!(next(&mut events), SwitchEvent::Ask(Question::SessionDead));
    }

    #[test]
    fn another_question_with_a_dead_owner_goes_to_the_user() {
        let (sender, mut events) = unbounded();
        let _task = start(
            target(),
            owner(),
            |_: &Puuid| true,
            Arc::default(),
            sender,
            ask_question(Question::MatchOpen),
        );
        assert_eq!(next(&mut events), SwitchEvent::Ask(Question::MatchOpen));
    }

    #[test]
    fn a_cancel_beats_the_answer_of_the_dead_owner() {
        let (sender, mut events) = unbounded();
        let (go, gone) = channel::<()>();
        let task = start(
            target(),
            owner(),
            |_: &Puuid| true,
            Arc::default(),
            sender,
            move |_, prompts, _| {
                gone.recv().expect("go");
                assert!(!prompts.ask(Question::SessionDead));
                Err(RunError::Switch(SwitchError::Declined))
            },
        );
        task.cancel();
        go.send(()).expect("go");
        assert_eq!(
            next(&mut events),
            SwitchEvent::End(SwitchEnd::Failed(RunError::Switch(SwitchError::Declined)))
        );
    }

    fn next(events: &mut UnboundedReceiver<SwitchEvent>) -> SwitchEvent {
        block_on(events.next()).expect("event")
    }

    #[test]
    fn the_steps_come_in_the_order_of_the_switch() {
        let (sender, mut events) = unbounded();
        let gate = Arc::new(QuitGate::default());
        let steps = [
            SwitchStep::UnlockPrompt,
            SwitchStep::ClosingClient,
            SwitchStep::RestoringSession,
            SwitchStep::WaitingForSignIn,
        ];
        let _task = start(
            target(),
            None,
            never,
            gate,
            sender,
            move |target, _, observer| {
                assert_eq!(target.account, "Smurf#TR");
                steps.into_iter().for_each(|step| observer.step(step));
                Ok(GOOD)
            },
        );
        for step in steps {
            assert_eq!(next(&mut events), SwitchEvent::Step(step));
        }
        assert_eq!(
            next(&mut events),
            SwitchEvent::End(SwitchEnd::Finished(GOOD))
        );
    }

    /// A switch that asks one question.
    fn ask_once(
        _: &Target,
        prompts: &dyn SwitchPrompts,
        _: &dyn SwitchObserver,
    ) -> Result<SwitchOutcome, RunError> {
        if prompts.ask(Question::MatchOpen) {
            Ok(GOOD)
        } else {
            Err(RunError::Switch(SwitchError::Declined))
        }
    }

    #[test]
    fn the_answer_goes_back_to_the_switch() {
        for yes in [true, false] {
            let (sender, mut events) = unbounded();
            let task = start(target(), None, never, Arc::default(), sender, ask_once);
            assert_eq!(next(&mut events), SwitchEvent::Ask(Question::MatchOpen));
            let expected = if yes {
                task.confirm();
                SwitchEnd::Finished(GOOD)
            } else {
                task.cancel();
                SwitchEnd::Failed(RunError::Switch(SwitchError::Declined))
            };
            assert_eq!(next(&mut events), SwitchEvent::End(expected));
        }
    }

    #[test]
    fn a_question_with_no_popup_is_a_no() {
        // The popup side is gone: the task is dropped.
        let (sender, mut events) = unbounded();
        drop(start(
            target(),
            None,
            never,
            Arc::default(),
            sender,
            ask_once,
        ));
        assert_eq!(next(&mut events), SwitchEvent::Ask(Question::MatchOpen));
        assert_eq!(
            next(&mut events),
            SwitchEvent::End(SwitchEnd::Failed(RunError::Switch(SwitchError::Declined)))
        );
    }

    #[test]
    fn a_cancel_ends_the_wait_and_each_question_after_it() {
        let (sender, mut events) = unbounded();
        let (go, gone) = channel::<()>();
        let task = start(
            target(),
            None,
            never,
            Arc::default(),
            sender,
            move |_, prompts, _| {
                let left = Duration::from_secs(2);
                assert_eq!(prompts.wait_for_game(left), WaitControl::Continue);
                gone.recv().expect("go");
                assert_eq!(prompts.wait_for_game(left), WaitControl::Cancel);
                assert!(!prompts.ask(Question::MatchOpen));
                assert!(prompts.is_cancelled());
                Err(RunError::Switch(SwitchError::WaitCancelled))
            },
        );
        let wait = SwitchEvent::Wait(Duration::from_secs(2));
        assert_eq!(next(&mut events), wait);
        task.cancel();
        go.send(()).expect("go");
        assert_eq!(next(&mut events), wait);
        assert_eq!(
            next(&mut events),
            SwitchEvent::End(SwitchEnd::Failed(RunError::Switch(
                SwitchError::WaitCancelled
            )))
        );
    }

    #[test]
    fn a_panic_gives_an_end_and_opens_the_gate() {
        let (sender, mut events) = unbounded();
        let gate = Arc::new(QuitGate::default());
        let _task = start(
            target(),
            None,
            never,
            Arc::clone(&gate),
            sender,
            |_, _, observer| {
                observer.step(SwitchStep::ClosingClient);
                panic!("a panic of the test");
            },
        );
        assert_eq!(
            next(&mut events),
            SwitchEvent::Step(SwitchStep::ClosingClient)
        );
        assert_eq!(next(&mut events), SwitchEvent::End(SwitchEnd::Crashed));
        assert!(gate.try_quit());
    }

    #[test]
    fn a_quit_before_the_close_ends_the_switch_and_drops_its_data() {
        struct Secret(Arc<AtomicBool>);
        impl Drop for Secret {
            fn drop(&mut self) {
                self.0.store(true, Ordering::SeqCst);
            }
        }
        let (sender, mut events) = unbounded();
        let gate = Arc::new(QuitGate::default());
        assert!(gate.try_quit());
        let erased = Arc::new(AtomicBool::new(false));
        let secret = Secret(Arc::clone(&erased));
        let _task = start(
            target(),
            None,
            never,
            gate,
            sender,
            move |_, _, observer| {
                let _secret = secret;
                observer.step(SwitchStep::ClosingClient);
                unreachable!("the close must not start");
            },
        );
        assert_eq!(next(&mut events), SwitchEvent::End(SwitchEnd::Crashed));
        assert!(erased.load(Ordering::SeqCst));
    }

    #[test]
    fn a_change_of_the_list_sends_its_steps_and_holds_the_gate() {
        let (sender, mut events) = unbounded();
        let gate = Arc::new(QuitGate::default());
        let inner = Arc::clone(&gate);
        let work = Work::Remove("Main#EUW".to_owned());
        start_work(work, Arc::clone(&gate), sender, move |work, step| {
            assert_eq!(work.account(), "Main#EUW");
            step(WorkStep::Write);
            assert!(!inner.try_quit());
            Ok(WorkResult::Removed)
        });
        assert_eq!(next(&mut events), SwitchEvent::WorkStep(WorkStep::Write));
        assert_eq!(
            next(&mut events),
            SwitchEvent::WorkEnd(WorkEnd::Finished(WorkResult::Removed))
        );
        assert!(gate.try_quit());
    }

    #[test]
    fn a_quit_at_the_gesture_stops_the_write() {
        let (sender, mut events) = unbounded();
        let gate = Arc::new(QuitGate::default());
        let inner = Arc::clone(&gate);
        let work = Work::Remove("Main#EUW".to_owned());
        start_work(work, gate, sender, move |_, step| {
            step(WorkStep::Unlock);
            assert!(inner.try_quit());
            step(WorkStep::Write);
            unreachable!("the write must not start");
        });
        assert_eq!(next(&mut events), SwitchEvent::WorkStep(WorkStep::Unlock));
        assert_eq!(next(&mut events), SwitchEvent::WorkEnd(WorkEnd::Crashed));
    }

    #[test]
    fn the_app_cannot_quit_while_the_files_change() {
        let (sender, _events) = unbounded();
        let gate = Arc::new(QuitGate::default());
        let observer = TaskObserver {
            events: sender,
            gate: Arc::clone(&gate),
        };
        for step in [SwitchStep::ClosingClient, SwitchStep::RestoringSession] {
            observer.step(step);
            assert!(!gate.try_quit(), "{step:?}");
        }
        observer.step(SwitchStep::WaitingForSignIn);
        assert!(gate.try_quit());
        assert!(!gate.enter(), "a quit stops each critical part after it");
    }
}
