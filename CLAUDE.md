@AGENTS.md

## Project

Bladesurge is a tray app for Windows that switches the Riot account in Riot Client. Onar is the only user and makes all decisions. The full rule set is the pinned issue #1 Working agreement. `AGENTS.md` above holds the short copy.

The app is in Rust with GPUI. The Rust workspace has two crates: `crates/bladesurge-core` and `crates/bladesurge`. See `docs/architecture.md`. The check commands are in the Commands table of `AGENTS.md`.

Onar set the split of the work: Onar explains (10 percent), the agents do the work (80 percent), Onar reviews (10 percent).

## Hard limits

- **No session data outside the vault.** No session, cookie, token, PIN or password in the repo, an issue, a PR, a log or a test. Tests use synthetic data.
- **Do not read the secrets of Onar.** Read only the key names of the Riot session file. Do not print or copy a value.
- **No passwords.** Bladesurge never stores a Riot password and never types one into a sign-in form.
- **No plain text on the disk.** Bladesurge writes session data only to the encrypted vault and to the session file that Riot Client reads.
- **Short life in memory.** Keep a key or decrypted session data in memory only for the time of one switch. Then erase it.
- **Do not touch the games.** No code injection, no memory reads, no debugger, no input automation. The games run Vanguard. Bladesurge never stops or changes Vanguard.
- **Local API.** Bladesurge can use the local API of Riot Client and of the LoL client on the loopback address: read calls and the clean close. It sends no credentials. The password of the lockfile is a secret. See `docs/riot-session.md` section 7.
- **Live accounts.** Do not stop Riot Client or a game, and do not switch the account, without an approval of Onar in the session.
- **Cryptography.** Use reviewed packages and the Windows APIs. Do not write a cipher or a key derivation.
- **Never:** push to `main`, merge a PR, force-push, publish a release, spend credits on a paid service, or add a secret to the repo.
- **Checks.** Run the format check, the build, the tests and the lint on the PC before each PR. Write the results in the PR. GitHub Actions runs the same checks on the PR (#52). Do not change the workflow file without an issue.
- **Text.** All text in ASD-STE100, also the UI text.

## Workflow rules

- Every job is a GitHub issue. Nothing starts without an issue.
- The plan goes in the issue. Onar approves it before any code. This is gate 1.
- Onar reviews and merges every PR. Agents never merge. This is gate 2.
- Branches: `<type>/<issue number>-<short-name>`, from `main`.
- Commits: Conventional Commits with the area as the scope. The body ends with `Refs #N`. The last commit has `Closes #N`.
- Record every decision in `docs/decisions.md` with its reason.
- When a decision is necessary, interview Onar with AskUserQuestion: 2 to 4 options, the recommended one first with "(Recommended)" in its label.

## Agent workflow

An implementation session starts with `claude --agent lead`. The lead runs as the main session and starts the other agents. A design session is the plain main session on the biggest model.

| Role | File | Model | Effort | Tools | Job |
|---|---|---|---|---|---|
| Design | none, the main session | Fable or Opus | default | all | The architecture and the discussion with Onar |
| Lead | `.claude/agents/lead.md` | opus | medium | all | Plans the issue, gives tasks to the other agents, judges the result |
| Worker | `.claude/agents/worker.md` | sonnet | medium | all | Writes the code for one issue |
| Reviewer | `.claude/agents/reviewer.md` | opus | high | Read, Grep, Glob, Bash (read-only use) | Examines the change against the issue and the tests |
| Explore | `.claude/agents/explore.md` | haiku | default | no Write, Edit, NotebookEdit | Finds files and code. Replaces the built-in Explore agent, so each search runs on a small model |
| Test runner | `.claude/agents/test-runner.md` | haiku | default | Bash, PowerShell, Read, Grep, Glob | Runs the build, the tests and the lint. Reports only the failures |

### The sequence for one issue

1. The lead reads the issue. If no issue exists, it stops.
2. The lead writes the plan in the issue: the target files, the change, the limits, and the test that proves completion.
3. **Gate 1.** The lead stops and waits for the approval of Onar.
4. The lead makes the branch from `main`.
5. The lead gives the worker a task: the target, the change, the limits, the files it may edit, and the acceptance test.
6. The lead gives the build and the tests to the test runner.
7. The lead gives the change to the reviewer.
8. If the reviewer finds a defect, the lead sends it to the worker and repeats steps 6 and 7.
9. The lead opens the PR with `Closes #N`. **Gate 2.** Onar reviews and merges.

### The escalation ladder

When the worker fails, the lead escalates in this order and writes each step in the issue:

1. Make sure that the worker can test its own work. If not, add the test first.
2. Run the worker again at effort `high`.
3. Run the worker again on `opus` at effort `medium`.

### Parallel work

- Do one issue at a time while the issues depend on each other.
- Use Orca workers only when two or more issues are independent. Each worker gets its own worktree. Use the `orchestration` skill, and select the model and the effort for each worker.
- Do not use more agents for work that is one chain of steps, or that fits in one context.

## Notes for Claude Code

- **Interview.** In an interactive session, interview Onar with AskUserQuestion. Give 2-4 options. Put the recommended option first and add "(Recommended)" to its label. For layout questions, put an ASCII wireframe in the `preview` of each option. If Onar asks to see the interview, write it as text.
- **Plan.** Write the approved plan in the issue before you start the work.
- **Artifacts.** Follow the artifact rule in #1: publish a private artifact, link it in the issue, write the result as text, then delete the artifact.
- **Attribution.** Do not add a `Co-Authored-By` line to commits. Do not add the "Generated with Claude Code" footer or a session link to PRs. This rule replaces the default attribution of Claude Code.
- **Tokens.** Do one issue in one session. Do not start subagents for work that you can do with a few tool calls. Do not read a whole doc when the issue names a section.
- **Memory.** The project memory of Claude Code also holds the rules and the decisions. If the memory and #1 are different, #1 is correct. Then update the memory.
