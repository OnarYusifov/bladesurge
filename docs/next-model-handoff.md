# Bladesurge: handoff after the distribution interview

## Implementation on 2026-12-19

PRs #43 and #44 landed on main by rebase. They closed #31 and #35.
Check [#32](https://github.com/OnarYusifov/bladesurge/issues/32) for the latest commit, checks and PR.
Use the current issue comments for each later checkpoint. Check the branch and open PRs before you start work.
Onar allowed the agent in this session to review and rebase merge each new PR after the required checks pass.
Only Onar runs live account tests and controls releases.

The app reads preferences in `crates/bladesurge/src/preferences.rs`. The setup checks are in `setup.rs`.
Use `--popup-preview settings`, `setup`, `setuphello`, `options` or `onegame` with the debug app.
The settings rows show the saved values. Each feature issue must connect its own controls.
Keep the defaults and preserve all other choices. Add Updates, Diagnostics and Help when their actions work.
The order after #32 is #15, #33, #14, #16, #34, #38, #36, #39, #37 and #40.
Use the [distribution plan](distribution-plan.md) for all dependencies and acceptance tests.
For #15, apply section 7 to Add account too. The decision in #42 replaces the open question below.

## Status after the review on 2026-12-18

Onar approved the full issue order and the posted plans. See #42 for the section 15 decisions.
The [private design review](https://github.com/OnarYusifov/bladesurge/issues/31#issuecomment-7824087046) has nine new groups.
Onar approved all new screens on 2026-12-19. PR #43 contains the design for #31.
PR #44 contains the independent proof for #35.
Keep Add account on the left. Put the gear next to Quit on the right.
The [audit](figma-distribution-audit.md) links each new frame. The design describes the target app.
The current app still needs the implementation issues and the tests in #40.

The original handoff below records the state at #30. The review above replaces its pending policy questions.

## Original handoff from #30

Read this file first after switching models.
The user requested planning, not implementation, in this run.
The current branch is `docs/30-distribution-plan`.
The implementation baseline is `main` at `9b51280`.
Recheck Git and GitHub before changing anything.

## Goal

Finish the full planned application and prepare distribution to friends.
This planning run records the decisions, Figma audit, issues and release acceptance criteria.
The first release targets Windows 11 x64 and uses a per-user installer.
Do not reduce the goal to account switching alone.

## Read order

1. Read issue #1 and AGENTS.md.
2. Read CONTRIBUTING.md.
3. Read [the complete plan](distribution-plan.md).
4. Read [the Figma audit](figma-distribution-audit.md).
5. Read planning issue #30, distribution parent #27 and their current comments.
6. Read the next task's issue and all its comments.
7. Read only the doc sections that task names.

The approved choices are in section 3 of the plan and docs/decisions.md.
Do not ask the 27 interview questions again.
The proposed details in section 15 need review; do not silently treat them as interview answers.

## First action

Check whether Onar approved the final plan and the proposed policies after this handoff.
If not, present those concrete items for review.
The product choices are already approved. No second interview about them is necessary.

After that review, start #31, the Figma extension.
The separate synthetic distribution proof #35 is also ready for planning approval.
Do not start production updates before its failure tests pass.
Do not start new UI code before Onar approves the relevant Figma screens.

This handoff does not authorize agent spawning, paid services, live Riot operations, PR merges or release publication.
Use the current session's instructions for delegation.

## Approved product choices

- Recovery immediately saves the renewed session and reopens Riot Client. Explain the restart.
- Windows Hello comes before capture/recovery closes Riot Client. Never retain the key during waits.
- Auto capture is optional and off by default. It gives a notice and a defer action.
- Capture once when enabled, then after observed manual sign-ins. Do not capture merely because the app starts.
- Generate names such as Account 1. Match existing records after unlock and keep their names.
- Defer capture during play or while the LoL client is open. Ignore the app's own sign-ins.
- Keep settings inside the popup and provide a short first-run checklist.
- Startup, LoL settings protection and reporting are opt-in. Updates are on by default and can be disabled.
- LoL settings use the user's existing files. Relock on League exit, normal app quit and the first start after a crash.
- Reset the vault only after an explanation and explicit confirmation. No password fallback or backup/export feature.
- Uninstall asks whether to keep local data, with Keep selected.
- Use NSIS, self_update and signed archives. Onar holds the private key and an encrypted offline backup.
- The source is public and the downloads go in this repo (#49). Keep Figma private.
- Install updates only when no game, LoL client or account operation is active.
- Restore the previous app after a failed startup check, only with compatible data formats.
- Use one update channel, starting at 0.1.0. Version 1.0.0 follows successful acceptance and friends' testing.
- Use GlitchTip's free hosted plan for optional reports. Sentry's hosted service was not selected.
- A Sentry-compatible Rust SDK may send limited reports to GlitchTip. Prove compatibility and filtering first.
- No dumps, attachments, session data, account details or raw error text go into reports.
- No paid publisher signing for the friends-only release. GitHub Actions runs the checks only (#52). No automatic release publication.

## Issue map

| Issue | Job |
|---|---|
| #30 | This plan and handoff; documentation PR only |
| #31 | New Figma screens, corrected recovery text and visual approval |
| #35 | Synthetic installer, signature and rollback proof |
| #32 | Settings, preferences and first run |
| #15 | Immediate dead-session recovery and shared save/reopen transaction |
| #33 | Automatic capture |
| #14 | Shared LoL settings protection |
| #16 | Start with Windows |
| #34 | Vault failures and confirmed reset |
| #38 | Local logs and optional GlitchTip reports |
| #36 | Installer and uninstall |
| #39 | Local release tooling, licences, privacy/help and Riot compatibility review |
| #37 | Production signed updates and automatic rollback |
| #40 | Full acceptance and second-PC tests |
| #27 | Parent distribution scope; stays open until the release work is complete |

New implementation issues have needs-info while the final plan or their designs/proofs await approval.
That label does not mean the existing approved product decisions are missing.
Move each issue to in-progress only when its gates are satisfied.

## Figma findings

File: https://www.figma.com/design/iWBw2WiiyEH4l4ctpraV0t/.
Pages: Screens 0:1, Components 4:4, Foundations 4:5.
The library has 13 component sets, 80 variants and nine standalone icons.
The popup is dark and 320 pixels wide, with no active-account dot.

Settings, first run, capture, updates, rollback, diagnostics and reset screens are missing.
The visible switch order already puts Hello before close. Only the frame names are stale.
The recovery screen at 8:1132 still asks for Save session and describes the old order.
Do not reverse the already-correct visible switch steps.
Do not export Riot artwork from Figma into either repository.

## Code entry points

| Area | Existing files |
|---|---|
| Core save | crates/bladesurge-core/src/riot/save.rs |
| Switch and sign-in wait | crates/bladesurge-core/src/riot/switch.rs and launch.rs |
| Account identity and file checks | crates/bladesurge-core/src/riot/identity.rs and files.rs |
| Vault format | crates/bladesurge-core/src/vault/format.rs; current magic BSV1 |
| Windows Hello | crates/bladesurge/src/hello.rs |
| Account work | crates/bladesurge/src/work.rs and switch_task.rs |
| UI state and rendering | crates/bladesurge/src/popup_model.rs, popup_view.rs and popup.rs |
| UI text and preview | crates/bladesurge/src/ui_text.rs and preview.rs |
| Locks | crates/bladesurge/src/single_instance.rs and config.rs |
| Client launch | crates/bladesurge/src/riot_start.rs and riot_installs.rs |
| Current logging | crates/bladesurge/src/log.rs; standard error only |

The current manual save closes before Hello and does not reopen the client.
The approved timing change explicitly covers recovery and capture.
Review whether manual Add account should change too; do not infer that decision.

## Validation and release boundary

Run the four checks in AGENTS.md and a release build for app changes.
The latest merged PR reports 441 tests. The planning run did not rerun them.
Use synthetic files, fake APIs and local test signing keys for failure tests.
Never inspect real session values, dump a live process, or use live accounts in automation.

The app's reset and updater tests must prove data preservation on every interrupted step.
A checksum alone does not authenticate an update.
An ordinary release tag is not a trusted package identity.
Automatic rollback must not restore stale session data or cross an incompatible migration.
The exact package versions and helper design remain outputs of #35.

Read section 16 of the plan before declaring the application complete.
Record every acceptance result in #40.
Onar tests real accounts, reviews PRs, merges and publishes.
No release or production service was created in this planning run.
