# AGENTS.md

This file gives instructions to all AI agents that work in this repo: Claude, Codex and other agents. Each session reads this file, so keep it short.

## Read this first

1. Read the pinned issue #1 Working agreement. It is the full rule set. If this file and #1 are different, #1 is correct.
2. Read the issue for your task, and all its comments.
3. Read [`CONTRIBUTING.md`](CONTRIBUTING.md) for the labels, the branches, the commits and the PRs.
4. Read only the doc sections that the issue names. Do not read all the docs. This saves tokens.

## Project

Bladesurge is a small tray app for Windows. It switches the Riot account in Riot Client. Onar selects an account and a game in the tray popup. Bladesurge then closes Riot Client, restores the saved session of that account and opens Riot Client at the game. Onar presses Play. The app saves sessions, not passwords. The sessions stay in an encrypted vault. All decisions are in `docs/decisions.md`.

| Topic | Decision | Issue |
|---|---|---|
| Users | First distribute to friends on Windows 11 x64. The source is public | #27, #30, #49 |
| Stack | Rust with GPUI. The tray icon comes from the `tray-icon` crate. The spike of #4 proved that they work together | #4 |
| Sign-in | The app restores a saved session. It never stores and never types a password | #3 |
| Vault | The sessions are encrypted with AES-256-GCM. Only a Windows Hello gesture gives the key (`KeyCredentialManager`). The design is in `docs/vault.md` | #5 |
| Tray flow | Each account row has a LoL button and a VAL button. One click, one unlock, then Riot Client opens at the game. Onar presses Play | #1, #10 |
| Game open at a switch | The app asks before it closes a game, only when a match or a champion select can be in progress | #6 |
| Local API | The app uses the local API of Riot Client for a clean close, the identity of the account and the result of a restore | #3 |
| Dead session | Sign in by hand. Unlock before the close, save immediately and reopen Riot Client. Explain the restart | #15, #30 |
| LoL settings | One shared set of the settings files stays read-only. A toggle in the tray unlocks it, until League of Legends closes | #14 |
| Design | Minimal and clean. No eyebrow text. Dark only, a dense monochrome command panel, game icons on the buttons | #11 |
| Delivery | One PR for each issue, rebase merge only. GitHub Actions runs the checks. There is no automatic release | #1, #52 |
| Distribution plan | The approved choices and the remaining work are in `docs/distribution-plan.md`. The next-model entry is `docs/next-model-handoff.md` | #30 |

## When to stop and when to choose

- **A small detail that the spec does not give** (a spacing value, a field order, a text in an error state): select the simplest option that agrees with the decisions. Write it in your issue comment.
- **A layout, a flow, a security detail or a new package that the spec does not give:** do not decide. Add `status: needs-info`, write the options and your recommendation in a comment, and stop. In an interactive session, interview Onar instead.
- **The same check fails after 3 attempts:** add `status: blocked`, write what you tried, and stop.
- **Never:** push to `main`, merge a PR, force-push, publish a release, spend credits on a paid service, or add a secret or personal data to the repo.

## Cautions

- **Session data is a secret.** A session gives full access to a Riot account. Session data never goes into the repo, an issue, a PR, a log, a test or the context of an agent. An agent can read the key names of the Riot session file. An agent must not read the values.
- **Live accounts.** Do not stop Riot Client or a game on the PC of Onar without an approval in the session. Do not switch the account without an approval. A match can be in progress.
- **The games.** The games run the Vanguard anti-cheat. Bladesurge does no code injection, no memory reads, no debugger and no input automation. It only stops processes, reads and writes the local files of Riot Client, uses the local API of Riot Client and of the LoL client, and starts Riot Client with launch arguments. It never stops Vanguard.
- **The token change.** Riot Client changes its tokens while it runs. An old copy of a session can be dead. Close the client cleanly and save the outgoing account at each switch. See `docs/riot-session.md` section 6.
- **Riot Client changes.** Riot does not document the session file. An update of Riot Client can change it. Keep the knowledge of the file format in one module. Tests use synthetic files.
- **Account names.** Do not write the Riot ID of an account in the code, the docs or an issue. Examples use synthetic names, such as `Main#EUW`.
- **Stack.** Rust with GPUI is decided. Each other package comes with an issue. Do not add a package without an issue.
- **Design.** The design is minimal. It has no eyebrow text (the small label above a heading). The design is in `DESIGN.md`. Do not decide a layout alone.

## Rules

This is a short copy of the rules in #1.

1. Onar makes all decisions. The agent does all the work.
2. When a decision is necessary, interview Onar with multiple-choice questions, or stop as the section above tells you. Give a recommendation. Do not decide.
3. Never decide a layout, a flow or a security detail alone.
4. Every job is a GitHub issue. Write the plan in the issue. Start the work only after Onar approves the plan.
5. If you have a question, ask Onar. Do not make an assumption.
6. Onar reviews and merges all PRs. One PR for each issue.
7. Do not add Claude attribution to commits or PRs.
8. Write all text in ASD-STE100. This includes the UI text.
9. If a widely used and reliable package does the job, use it. Do not write a custom package. This applies most to cryptography.
10. Anything that is customizable must be easy to change. Timeouts, paths, launch arguments and content are data.

## Commands

| Task | Command |
|---|---|
| Check the format | `cargo fmt --check` |
| Build | `cargo build` |
| Run the tests | `cargo test` |
| Lint | `cargo clippy --all-targets -- -D warnings` |
| Run the app | `cargo run -p bladesurge` |
| Show the issues of a milestone | `gh issue list --milestone "<title>"` |
| Show the issues for Claude | `gh issue list -l "owner: claude"` |

## Docs

| Path | Content |
|---|---|
| `docs/decisions.md` | All decisions, with the date, the reason and the issue |
| `docs/glossary.md` | The words that the docs and the code use |
| `docs/riot-session.md` | How Riot Client keeps a session, the local API, the processes, and the sequences of a save and a restore |
| `docs/vault.md` | The vault key from Windows Hello, the cipher, the file format, the fallback and the threat model |
| `docs/architecture.md` | The two crates, the modules of the app, and the rule for the core |
| `DESIGN.md` | The visual design, the components, the behaviour of the popup and the UI text |
| `docs/distribution-plan.md` | The distribution interview, dependencies, proposed policies and release acceptance tests |
| `docs/figma-distribution-audit.md` | The inspected Figma nodes, existing components and missing screens |
| `docs/next-model-handoff.md` | The next task, approval gates and implementation entry points |
| `.claude/agents/` | The Claude agent roles: lead, worker, reviewer, Explore, test-runner. The workflow is in `CLAUDE.md` |

## How to write STE

- Write procedural sentences with a maximum of 20 words. Write descriptive sentences with a maximum of 25 words.
- Write only one instruction in each sentence. Use the imperative for instructions.
- Use the active voice and the simple tenses.
- Use common, simple words. Use one word for one meaning. Use the words in `docs/glossary.md`.
- Do not omit the articles (a, an, the).
- Write a maximum of 6 sentences in a paragraph.
