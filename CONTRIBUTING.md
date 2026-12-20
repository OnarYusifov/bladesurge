# Work on Bladesurge

**Every job is a GitHub issue.** This includes features, bugs, setup, research and decisions. Nothing starts without an issue. Then the issue list always shows what is planned, who does it and what is blocked.

The full rule set is #1 Working agreement. Onar makes all decisions.

## Open an issue

Select **New issue** and select a form:

| Form | Use it for | Title | Labels it adds |
|---|---|---|---|
| Feature | A new function in the app | `Subject: outcome` | `type: feature`, `status: needs-triage` |
| Task | Planned work: setup, config, refactor, docs | `Subject: outcome` | `type: task`, `status: needs-triage` |
| Bug | Something does not work correctly | `Bug: ...` | `type: bug`, `status: needs-triage` |
| Decision | Onar must select one option | `Decide: ...` | `type: decision`, `owner: onar`, `status: needs-triage` |
| Research | Find the facts for a decision or a plan | `Research: ...` | `type: research`, `status: needs-triage` |

Write the title as a short sentence: the subject, a colon, then the outcome. Example: `Switch: the app starts the selected game after the session is restored`.

One issue for each job. A big job gets a checklist in the issue, or more issues that link to each other with `#N`.

Do not paste session data, a PIN, a password or a Riot ID in an issue.

## Triage

An issue is triaged when it has **one label from each required group** and a milestone. Then remove `status: needs-triage`.

| Group | Required | Labels | Meaning |
|---|---|---|---|
| Type | one | `type: feature`, `type: task`, `type: bug`, `type: decision`, `type: research`, `type: chore`, `type: docs` | The kind of work |
| Priority | one | `P0: critical` | Blocks the next milestone or breaks the daily use. Stop other work. |
| | | `P1: high` | Necessary for the next milestone |
| | | `P2: medium` | Necessary before the first real use |
| | | `P3: low` | Nice to have, or later |
| Area | one or more | `area: repo`, `area: riot`, `area: vault`, `area: tray`, `area: design`, `area: lol-settings`, `area: security` | The part of the project |
| Owner | one | `owner: onar` | Onar acts: decisions, reviews, tests with the real accounts |
| | | `owner: claude` | Claude does the work in the repo |
| Size | one | `size: S` (less than 2 hours), `size: M` (about half a day), `size: L` (one day or more) | The approximate effort |
| Env | if relevant | `env: dev`, `env: prod` | Where it happens |
| Status | if relevant | `status: in-progress` | Work started |
| | | `status: blocked` | Waits for something outside the repo. A comment tells what. |
| | | `status: needs-info` | The work cannot continue without more information |

Labels to close an issue without the work: `duplicate`, `invalid`, `question`, `wontfix`.

The labels are data in [`.github/labels.yml`](.github/labels.yml). To change a label, change that file in a PR and apply it with `gh label create <name> --color <hex> --description "<text>" --force`. There is no workflow for the labels. The only workflow in the repo is the CI workflow, which runs the checks (#52).

## Milestones

| Milestone | Result |
|---|---|
| M0 Foundations | The rules, the GitHub setup, the research on the Riot session, the tray and the vault key, the Rust workspace |
| M1 Switch core | The vault, the save of a session, and one full switch that starts a game |
| M2 Tray app | The visual design, the tray popup, the account management, the lock of the LoL settings |
| M3 Daily use | The dead session flow, the start with Windows, the error states |
| M4 Distribution | The complete app, installer, signed updates, diagnostics and acceptance on a second PC |

The milestones have no due dates.

## Do the work for an issue

1. Make sure that Onar approved the plan in the issue. If there is no plan, write it first. If the plan needs decisions, interview Onar.
2. Add `status: in-progress`.
3. Make a branch from `main`: `<type>/<issue number>-<short-name>`. Example: `feat/10-switch`.
4. Make small commits (see below).
5. Run the checks on your PC. The commands are in the Commands table of [`AGENTS.md`](AGENTS.md). GitHub Actions runs the same checks on the PR (#52). The repo has no automatic release.
6. Push the branch and open a PR into `main` with the template. Write `Closes #<issue number>` and the results of the checks in the PR body.
7. Onar reviews the PR and merges it.

Branch types: `feat`, `fix`, `docs`, `chore`, `refactor`, `test`.

A test with a real Riot account is a job for Onar. The agent writes the steps in the issue. Onar does them and writes the result.

## Commits

Use [Conventional Commits](https://www.conventionalcommits.org/) in STE. Use the area as the scope.

```
feat(vault): add the session encryption

The vault holds one encrypted record for each account.
The key never goes to the disk.

Refs #8
```

- Types: `feat`, `fix`, `docs`, `chore`, `refactor`, `test`, `build`, `perf`.
- Write the subject in the imperative and in lower case. Do not put a period at the end.
- The body tells why. Write it when the reason is not clear from the subject.
- End the body with `Refs #N`. The last commit of the job has `Closes #N`.
- Do not add a `Co-Authored-By` line.

## Pull requests

- One PR for each issue, into `main`.
- Use only rebase merge. Each commit lands on `main`, so each commit must be correct alone.
- Delete the branch after the merge.
- The repo is on the GitHub Free plan, so GitHub does not block a push to `main`. Never push to it directly.

## Decisions

1. Open an issue with the Decision form.
2. Write the options with the advantages and the disadvantages. Write your recommendation and the reason.
3. Onar selects an option. An agent interviews Onar with multiple-choice questions.
4. Write the choice in the "Decision" section of the issue.
5. Add an entry to [`docs/decisions.md`](docs/decisions.md) and a row to the table in #1.
6. Close the issue.

## Find work

- For Onar: `gh issue list -l "owner: onar"`
- For Claude: `gh issue list -l "owner: claude"`
- Open decisions: `gh issue list -l "type: decision"`
- Blocked: `gh issue list -l "status: blocked"`
- Not triaged: `gh issue list -l "status: needs-triage"`

## For developers

- Read #1 and [`AGENTS.md`](AGENTS.md).
- Write in ASD-STE100. The rules are at the end of [`AGENTS.md`](AGENTS.md).
- Use the words in [`docs/glossary.md`](docs/glossary.md).
