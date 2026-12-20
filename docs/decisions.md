# Bladesurge: decisions

Each decision has a date, a reason and an issue number.
Onar can change the defaults.

## CI checks (2026-12-20, #52)

Onar decided that GitHub Actions runs the checks, and that the README shows a CI badge.
This replaces "No CI/CD" from 2026-12-06 and "No CI" from 2026-12-17.

| Topic | Decision | Reason and issue |
|---|---|---|
| CI | GitHub Actions runs the format check, the lint, the build and the tests on each PR and on each push to `main` | The source is public. A visitor can see that the checks pass. #52 |
| Runner | A Windows runner of GitHub | Bladesurge builds only on Windows. A public repo uses the runners free of charge. #52 |
| Local checks | The agent runs the checks on the PC before each PR, as before | The CI run is a second check, not a replacement. #52 |
| Release | No automatic release. The workflow does not build an installer, does not sign and does not publish | Onar reviews and publishes each release. #39, #52 |
| Workflow safety | Read permission only, no secrets, each action pinned to a commit ID | A changed action must not get access to the repo. #52 |

## Public source (2026-12-20, #49)

Onar decided to make the source public, after a check of the Riot rules and of the repo.
This replaces "Keep source private" from 2026-12-17.

| Topic | Decision | Reason and issue |
|---|---|---|
| Source | The source is public | The repo shows the work on the GitHub profile of Onar. The source has no secret. #49 |
| Downloads | The downloads for friends go in this repo. There is no releases-only repository | A separate repository was necessary only to hide the source. #49, #39 |
| Licence | MIT | The same licence as the other public projects of Onar. #49, #50 |
| Riot notice | The README says that Riot did not approve Bladesurge and that the user accepts the risk | No Riot rule permits or prohibits an account switcher. #49 |
| Installer and downloads | No public installer or download before the Riot review of the distribution plan is complete | The risk is in the use and the distribution, not in the source. #49 |
| Figma | The Figma file stays private: only invited persons can open it | The docs contain the link, and the file holds Riot artwork. #49 |
| PR for the README | The agent of the 2026-12-20 session merges it after the checks pass | Onar asked the agent to merge. #50 |

## PR review (2026-12-19, #32)

Onar authorized the agent in this session to review and rebase merge each new PR after the required checks pass.
This lets the agent continue in dependency order. Keep one PR for each issue.
Onar controls releases and tests with live accounts. See #1.

## Visual review (2026-12-19, #31)

| Topic | Decision | Reason |
|---|---|---|
| Distribution screens (#31) | Onar approved all new [Figma screens](figma-distribution-audit.md#7-review-of-the-distribution-screens-31-2026-12-18). | The screens fit the existing popup. The gear sits beside Quit. |

## Distribution review (2026-12-18, #42)

Onar approved the full issue order after the review of section 15 in #30.
These decisions apply to the target app. Each feature still needs its tests.

| Topic | Decision | Reason |
|---|---|---|
| Settings (#42) | Keep Add account on the left. Group the Lucide gear and Quit on the right, with the gear first. Use Back inside the popup. See #31. | Keep the account action separate from the app controls. |
| Capture notice (#42) | Outside play, show a 10-second countdown before Windows Hello. Offer Defer and Save now. See #31 and #33. | Give the user time to defer without an extra click. |
| Close the notice (#42) | Close or Esc during the countdown defers the save. After the save starts, closing the popup only hides progress. See #33. | Avoid a surprise prompt. A file write must finish safely. |
| Manual retry (#42) | After Defer or a cancelled gesture, wait for Save session. Resume automatic capture on the next manual sign-in. See #33. | Respect a cancellation. |
| Play prevents capture (#42) | If a game or the LoL client prevents capture, wait for Save session. Do not start another countdown for that sign-in. See #33. | Do not interrupt the user after a game. |
| Reopen after capture (#42) | Open the Riot Client home screen after an ordinary capture. Keep the selected game for recovery. See #15 and #33. | Ordinary capture has no selected game. |
| Add account (#42) | Ask for Windows Hello before closing Riot Client. After a successful save, reopen Riot Client at the home screen. See #15. | A cancelled unlock leaves Riot Client open. |
| Save failure (#42) | Keep the previous vault. Erase the temporary data. Try to reopen Riot Client safely after a confirmed close. Show both results separately. See #15. | A failed save and a failed restart need different actions. |
| First start (#42) | Require a supported Windows version, Windows Hello, Riot Client and at least one supported game. Only optional choices can wait. See #32. | Account actions need a working installation. |
| Damaged preferences (#42) | Keep the damaged file for diagnosis. Restore the defaults automatically and tell the user. Only automatic updates start on. See #32. | The user can continue with known defaults. |
| Uninstall (#42) | Keep the Bladesurge key with retained data. Remove only that key when the user confirms Remove data. See #34 and #36. | A retained vault needs its key. |
| Disable LoL protection (#42) | Restore only the read-only attributes that Bladesurge changed. Preserve the user's original settings. See #14. | Some files were already read-only. |
| Shared LoL settings (#42) | Explain that all accounts share the files. Do not record a source account. Show a short warning about unsaved changes at lock. See #14 and #31. | The signed-in account does not prove who changed a file. |
| LoL files (#42) | Protect only `PersistedSettings.json` and `game.cfg`. Test both files across accounts. Leave `input.ini` alone. See #14. | Test the existing file set before changing another file. |
| Failed update (#42) | Allow 30 seconds for startup without vault access or migration. Restore the previous compatible app automatically on failure. Tell the user. Block automatic retries of that version. See #35 and #37. | A failed start must leave a usable app and the latest data. |

## Onar decided (2026-12-17, the distribution interview)

These decisions replace older entries where they differ. They describe the target, not completed implementation.
The full interview, issue order and acceptance criteria are in [the distribution plan](distribution-plan.md), issue #30.
See #31 for the new drawings and their review status.

| Topic | Decision | Reason and issue |
|---|---|---|
| First users | A small group of friends first; Windows 11 x64 | Prove the app on other PCs before wider distribution. #27, #40 |
| Installation | An NSIS installer for the current Windows user | No administrator rights or developer tools. #35, #36 |
| Source and downloads | Keep source private. Use a public releases-only repository. Replaced on 2026-12-20, see #49 | Friends need downloads without source access. #39 |
| Publisher signing | No paid Windows publisher signing for the friends release | Keep this release free. Test Windows warnings. #36, #40 |
| Recovery | Save immediately and reopen Riot Client. Explain the restart | Protect the renewed session before a later manual account change. #15 |
| Unlock order | Windows Hello before the close for capture and recovery | Cancellation then leaves the client open. Bound and erase the key. #15, #33 |
| Automatic capture | Off by default. When enabled, show a restart notice and a defer action | Automatic saving stays optional and visible. #33 |
| Capture trigger | Capture when enabled, then after observed manual sign-ins. Do not capture on each app start | Avoid repeated client restarts. #33 |
| Capture names | Generate Account 1, Account 2 and later unused names. Keep existing labels | No name entry is required during capture. #33 |
| Play during capture | Defer while a game or the LoL client is open | Do not interrupt play. #33 |
| Settings UI | Settings inside the popup; no separate window | Keep the compact design. #31, #32 |
| First run | A short checklist for Riot, Hello and optional preferences | Explain requirements before the first account operation. #32 |
| LoL protection | Opt-in using the user's current settings | Do not silently change a friend's settings policy. #14 |
| Temporary LoL unlock | Relock on League exit, normal app quit and the first start after a crash | No watcher is promised while Bladesurge is stopped. #14 |
| Startup | Off by default; current-user registry entry | The user selects startup behavior. #16 |
| App updates | Automatic check, download and install; on by default, with an off setting and manual check | Keep friends' apps current with user control. #37 |
| Update timing | Wait until no game, LoL client or account operation is active | Updates restart Bladesurge only. #37 |
| Update authenticity | Use self_update with signed archives. Prove the implementation first | No custom cryptography or checksum-only trust. #35, #37 |
| Update failure | Retain and restore the previous app after a failed startup check, when formats remain compatible | Preserve a working app without restoring stale sessions. #37 |
| Versions | One channel. Start at 0.1.0; use patches for fixes and minor versions for features | Keep the first release process simple. #39 |
| Version 1.0.0 | Require complete acceptance and friends' testing | A version number must reflect tested behavior. #40 |
| Signing key | Onar holds the key and an encrypted offline backup. Sign locally and document rotation | Agents never read the production key. #39 |
| Vault recovery | Explain failure and require confirmation before reset. Preserve the old vault until confirmation | No automatic loss of saved accounts. #34 |
| Vault fallback | Windows Hello remains required. No backup/export feature or app password | Keep the approved vault model. #34 |
| Uninstall | Ask whether to keep or remove local data. Select Keep by default | A reinstall can retain the accounts. #36 |
| Local diagnostics | Bounded local error logs and inspectable export | Help users report faults without session files. #38 |
| Remote diagnostics | Optional hosted GlitchTip, free plan only; off by default | Onar selected an alternative to Sentry's hosted service. #38 |
| Report content | Limited events only; no dumps, account details or session data | Reports must not expose secrets. Verify the actual payload. #38 |
| Delivery | Local checks, one PR per issue, Onar merges and publishes. No CI. "No CI" was replaced on 2026-12-20, see #52 | Preserve the working agreement. #1, #39 |

The report fields and the update helper still need review before production use.

## Onar decided (2026-12-06, the first brief)

| Topic | Decision | Reason |
|---|---|---|
| Goal | A minimal tray app that switches the Riot account in Riot Client | Today a switch needs many steps: close all, sign out, sign in, start the game. This tires the user. |
| Name | Bladesurge | Onar's choice. |
| Sign-in method | The app saves the session of an account and restores it. It does not save the password, if sessions work | A saved session gives the sign-in without the password. |
| Secrets on the disk | Nothing stays on the disk in plain text. A symmetric key encrypts the saved data | A copied file must not give access to an account. |
| Secrets in memory | Nothing stays in memory for a long time | A memory dump must not give access to an account. |
| Unlock for each switch | The app asks for an unlock at each switch | The key is not kept between switches. |
| Design | Clean and minimal. No eyebrow text and no other careless design language | Onar's choice. The details come in #11. |
| Scope | The first version only switches accounts. More functions can come later | Onar's choice. |
| Workflow | The same agent workflow as the other projects of Onar: issues, two gates, agent roles, worktrees for parallel work | Onar asked for a copy. The source is `valstats`. |
| Split of the work | Onar explains (10 percent), the agents work (80 percent), Onar reviews (10 percent) | Onar's choice. |

## Onar decided (2026-12-06, the first interview)

| Topic | Decision | Reason |
|---|---|---|
| Users | Only Onar, on one PC. A private repo. A portable program, no installer | The largest risk is the session restore. The packaging for other persons can wait. |
| Stack | Rust with GPUI. The tray icon comes from the `tray-icon` crate. The research #4 must prove that the two work together | The same stack as `bodex` and `valstats`. The UI is native, so the app can erase its memory. The unlock does not go through a browser engine. |
| Dead session | Bladesurge opens Riot Client at the sign-in. Onar signs in with "Stay signed in". Bladesurge saves the new session over the old one | No password is stored. A filled sign-in form breaks when Riot changes it. |
| Vault unlock | Windows Hello releases the key, if the research #5 proves that it works. If not, a PIN with a key that is bound to this PC (Argon2id and DPAPI) | Onar asked for the method that malware cannot use. The TPM holds the key. No program can copy it or find it by trial. Windows Hello is available on the PC (examined on 2026-12-06). |
| Vault unlock, the limits | Onar knows the two limits of Windows Hello | The session of the active account is in the file of Riot Client during the play. Malware can show its own Windows Hello prompt. |
| Tray flow | Each account row has a LoL button and a VAL button. One click, one unlock, then Bladesurge closes Riot Client, restores the session and starts the game | The example of Onar: League on account X, then VALORANT on account Y. |
| LoL settings | One shared set of `PersistedSettings.json` and `game.cfg` stays read-only. A toggle in the tray unlocks the set for a change, then locks it again | Today Onar locks the files by hand, so that each account has the same settings. |
| Repo | `OnarYusifov/bladesurge`, private, the branch `main` | The same setup as `valstats`. |
| Delivery | One PR for each issue, rebase merge only, Conventional Commits | The same as `valstats`. |
| Language | English only. All text in ASD-STE100, also the UI text | The same as `valstats`. |
| CI/CD | No CI/CD in the repo. The checks run on the PC of Onar. Replaced on 2026-12-20, see #52 | The same as `valstats`. One user, one PC. |
| Attribution | No Claude attribution in commits and PRs | The same as `valstats`. |

## Onar decided (2026-12-06, the second interview)

| Topic | Decision | Reason |
|---|---|---|
| A game is open at a switch (#6) | Bladesurge asks one question before it closes a game: "A game is open. Close it and switch?" | A wrong click during a match must not close the match. An exit from a match can give a penalty. |
| When the question comes (#6) | Only when a match can be in progress: when the match process of League of Legends runs, and each time VALORANT is open. The LoL client in the lobby closes with no question | League of Legends has a different process for the match. VALORANT has one process for the menu and the match. |
| Research plans (#3, #4, #5) | Approved (gate 1) | Onar read the plans in the interview. |
| Research run mode | #3 runs in the main session. #4 and #5 run as two Orca workers, each in its own worktree | #3 needs Onar for the tests with a real account. #4 and #5 are independent. |
| Design: the theme (#11) | Dark only | Onar's choice. |
| Design: the feel (#11) | A command panel: dense and monochrome, tight rows, one neutral palette, almost no colour | Onar's choice. The design directions start here. |
| Design: the game buttons (#11) | The game icons, with no text | Onar's choice. The icons are artwork of Riot. A release for other persons needs a new decision. |
| LoL settings: the lock after an unlock (#14) | Bladesurge locks the settings files again when League of Legends closes | The lock cannot be forgotten. |

## Onar decided (2026-12-06, the interview on the results of #3)

| Topic | Decision | Reason |
|---|---|---|
| Local API (#3) | Bladesurge uses the local API of Riot Client and of the LoL client on the loopback address: read calls, and one call for a clean close. It sends no credentials | Riot Client changes its tokens while it runs. Only a clean close writes the newest tokens to the session file. The API also tells which account is signed in and if a restore worked. |
| The question in the LoL client phases (#6) | Bladesurge also asks before a close in the phases ReadyCheck, ChampSelect, GameStart, InProgress, Reconnect and CheckedIntoTournament. The lobby closes with no question | A close in a ready check or a champion select costs a dodge. No match process runs at that time. |
| The session in plain text (#3) | The session of the active account stays in the session file of Riot Client until the next switch. Bladesurge moves it to the vault only at a switch | The simplest design. The shortcut of Riot Client continues to work for the last account. Onar knows that a program of the same Windows user can read the file during that time. |

## Onar decided (2026-12-06, the result of the session test)

| Topic | Decision | Reason |
|---|---|---|
| A session test for each game (#3) | No separate test of the session for each game | Riot Client holds one session for all games. Only two points are specific to a game: the copy of the session file of the LoL client, and the launch arguments of VALORANT. |
| The start of #9 (#3) | The test T1 is sufficient to start #9 | Onar proved by hand that a copy of the session file restores the sign-in of one account. Onar approved the plan of #9 after this result. |

## Onar decided (2026-12-06, the results of the spikes)

| Topic | Decision | Reason |
|---|---|---|
| Vault unlock (#5) | Windows Hello with `KeyCredentialManager`. The condition of the first interview is satisfied | Onar ran the spike two times. The signature is RSA PKCS #1 v1.5 with SHA-256, and the two key fingerprints are the same. The design is in `docs/vault.md`. |
| Tray and popup (#4) | Rust with GPUI is confirmed | Onar saw the spike: a click on the tray icon opens the popup, and a click in another place closes it. |
| Merge of #17 and #19 | Claude merged the two docs PRs | Onar gave the instruction for these two PRs on 2026-12-06. The rule that Onar merges all other PRs stays. |

## Onar decided (2026-12-06, the plan of #7)

| Topic | Decision | Reason |
|---|---|---|
| The source of GPUI (#7) | GPUI comes from the Zed git repo at one fixed commit (`rev` in `crates/bladesurge/Cargo.toml`), not from crates.io. A change of the commit is one deliberate step | The release 0.2.2 on crates.io has no `QuitMode::Explicit`. It stops the app when the last window closes, so a tray app cannot use it. GPUI has breaking changes between versions. Onar accepted the cost: the first build downloads about 430 MB and uses about 4 GB in `target/`. |
| The two crates (#7) | `bladesurge-core` has no UI, no Windows calls and no `unsafe` code. It reaches Windows, the files, the processes and the local API only through traits. `bladesurge` holds the UI and the Windows code | Tests of the vault, the session logic and the switch use fakes. They need no Riot Client and no real account. |
| The size of the app (#7) | A program of about 10 MiB that uses about 41 to 57 MB of memory is acceptable | The values of the spike #4. Onar approved them with the plan. |

## Onar decided (2026-12-06, the plan of #8 and the interview before the work)

| Topic | Decision | Reason |
|---|---|---|
| The account names (#8) | The index of the vault file holds the account names in plain text. The sessions and the PUUID are encrypted | The popup must show the account rows before an unlock. A person who reads the file sees the names, but gets no session. The other option was an unlock each time the popup opens. |
| The PIN fallback (#8) | The app has no PIN fallback now. The file format keeps a value for it | Windows Hello is proven. If Windows Hello is reset, Onar makes a new vault and signs in to each account again. |
| The record format (#8) | `serde` with `postcard` encodes the index and the records | Rule 9: a widely used package, not custom parsing code. The app reads the index before an unlock, so a tested parser is safer there. |
| The `windows` package (#8) | The Windows Hello code uses `windows` 0.62, the version of the GPUI tree | The program holds one version of the package. The spike used 0.101, which was not necessary. |
| The merge of the PR of #8 | Onar runs the self-test with Windows Hello and tells the result. If it passes, Claude merges the PR | Onar gave this instruction for this PR in the interview. The rule that Onar merges all other PRs stays. |
| A double click on the tray icon (#7) | No change now. Onar decides it with the design (#11) | The popup opens and closes immediately on a double click. This is a detail of the popup behaviour. |
| The merge of the PR of #7 | Claude merged PR #21 | Onar did the checks by hand and gave the instruction for this PR. |

## Onar decided (2026-12-06, the plan of #9 and the interview before the work)

| Topic | Decision | Reason |
|---|---|---|
| The HTTP package (#9) | `ureq` 3 makes the calls to the local API | A small package with blocking calls. The app needs no async runtime for three calls. |
| The JSON packages (#9) | `serde_json` reads the answers of the local API. The app also uses `serde`, which the workspace has from #8 | The answers are JSON. Onar approved the package with the plan. |
| The certificate of the local API (#9) | The app does not examine the certificate. This applies only to `127.0.0.1` and the port of the lockfile | Riot Client signs its certificate itself, so no check can pass. The request does not leave the PC. |
| The process list (#9) | The Windows API of the `windows` package (Toolhelp) lists the processes | No new package. |
| What a save contains (#9) | The full `Data` folder of Riot Client and the session file of the LoL client. The lockfile is never in a save | Onar confirmed the default of #3. The save continues to work if Riot divides the session into more files. |
| The unlock comes last (#9) | The save closes Riot Client first and asks for the gesture after that | The key is in memory only for the write. If Onar cancels the gesture, nothing is lost: the session stays in the session file. |
| Who runs the save (#9) | Only Onar runs `--save-active`. No agent runs it | The command closes Riot Client. |
| A game is open at a save (#9) | The save stops with an error. It has no forced stop and no question | The question of #6 and the forced stop come with #10. |
| The PUUID (#9) | It comes from the local API and stays only in the encrypted part of the vault | The PUUID is personal data. |

## Onar decided (2026-12-16, the first test of the save)

| Topic | Decision | Reason |
|---|---|---|
| "Stay signed in" at a save (#9) | If the local API tells `persistLogin: false`, the session file decides. It must hold a session of the active account. The app compares the claim `sub` of the `id_token` with the PUUID | The API told "not kept" for a sign-in that the file held. Without the comparison, an old session can go below a wrong name. |
| The package `base64` (#9, #10) | It becomes a direct package of `bladesurge-core` | The claims in the `id_token` are base64. The lock file had the package before. The core also uses `serde_json`, which the app has from #9. |
| The plan of #10 | Approved (gate 1) | Onar read the short form of the plan. |
| The merge of the PR of #9 | Onar runs the save with the real Riot Client. If it passes, Claude merges the PR | Onar gave this instruction for this PR. The rule that Onar merges all other PRs stays. |

## Onar decided (2026-12-07 and 2026-12-16, the plan of #10)

| Topic | Decision | Reason |
|---|---|---|
| The unlock in a switch (#10) | The unlock comes before the close of Riot Client. The save of #9 keeps its order | The PUUID is only in the encrypted part of the vault. A cancel, or an active account that is not in the vault, then closes nothing. The sessions stay in memory some seconds longer. |
| The forced stop (#10) | If a client process still runs after the clean close and the wait, the app stops it by force. It never stops Vanguard and never stops a game | Without it, one process that hangs stops each switch. |
| An open game (#10) | Onar closes the game by hand. The app waits a maximum of 3 minutes, then it stops the switch. This replaces the question of #6 for a game. The question stays for the LoL client | An app that closes a game can cost a match. |
| The first real switch (#10) | A command runs it: `--switch "<name>" lol` or `val`. Only Onar runs it | The popup has no accounts before #12. The command closes Riot Client and changes the account. |
| A dead session (#10) | The app tells Onar and stops. Riot Client stays at the sign-in | The full flow is #15. |
| The active account is not in the vault (#10) | The switch stops. It does not add accounts | The app must not lose a session, and a new account needs a name. |
| Riot Client does not accept the session in its file (#10) | The app waits 5 seconds, then it asks. After a "yes", it removes the session and does not save it. A record in the vault stays | Without the question, a session is lost when Riot Client is only slow. With a stop and no question, a dead session blocks each switch. |
| The merge of the PR of #10 | Onar does the test with two real accounts. If it passes, Claude merges the PR | Onar gave this instruction for this PR. The rule that Onar merges all other PRs stays. |
| The start of the game (#10) | The switch ends at the page of the game in Riot Client, signed in. Onar presses Play. This replaces "then the game starts" of the first interview | Riot removed the direct start in 2026. A call to the local API that starts the game is not documented and goes around a step of Riot. |
| "Stay signed in" is off (#10) | The app asks. If Onar continues, the switch does not save the active account | The session file holds nothing to save. |

## Onar decided (2026-12-16, the plan of #12)

| Topic | Decision | Reason |
|---|---|---|
| The active account in the list (#12) | No mark. The app stores nothing about the active account. This replaces the dot of #11 | The PUUIDs are encrypted, so the app cannot compare without an unlock. A remembered account is wrong after a sign-in by hand. |
| The game icons (#12) | The app reads them from the files of Riot on the PC | No artwork of Riot goes into the repo or the app. A release for other persons stays possible. |
| A look at the popup by an agent (#12) | An agent can open the popup with synthetic accounts, only when no game is open | The agent finds errors of the look before the test of Onar. |

## Onar decided (2026-12-16, the plan of #13)

| Topic | Decision | Reason |
|---|---|---|
| The text field (#13) | The app has its own small text field, after the example of GPUI. No new package | GPUI has no text field. The package `gpui-component` needs a different GPUI. The text field of Zed has the GPL licence. |
| The gesture for a rename (#13) | A rename and a remove need Windows Hello, the same as a save | The key of the vault also protects the list of the names against a change. |
| The unlock of the vault (#13, #27) | Windows Hello is required, also for other persons. The app has no own password | A Windows PIN is sufficient for Windows Hello. An own password is weaker and needs more code. |

## Defaults (2026-12-06)

| Topic | Default | Reason |
|---|---|---|
| The HKDF inputs (#8) | The input key is the Windows Hello signature. The salt is the 32-byte challenge of the vault. The info text is `Bladesurge vault key v1` | RFC 5869 recommends a salt and a text that names the use. A change of these values closes each vault that exists. A test holds the result. |
| The index limit (#8) | The index of the vault file has a maximum size of 64 KiB | A damaged file cannot cause a large allocation before the unlock. |
| The self-test (#8) | `cargo run -p bladesurge -- --vault-selftest` uses a temporary file and three gestures: make, write, read. The first run has one more gesture, because Windows Hello makes the key | The plan gave two gestures. The app does not keep the key between two operations, so each operation needs its own gesture. |
| The first save (#9) | When no vault exists, the save makes the vault and then unlocks it: two gestures, one time. Each later save has one gesture. The save never makes a vault when a vault file exists | The vault code of #8 stays as the reviewer examined it. A new vault over an old one destroys the saved sessions. |
| The checks before the close (#9) | The save reads the vault index, the process list, the lockfile, the sign-in state and the PUUID before it closes Riot Client. It reads the process list a second time directly before the close | A failure costs nothing while Riot Client is open. A game can start during the checks. |
| The LoL client is open at a save (#9) | The save stops with an error: close the LoL client first | A close of the LoL client in a champion select costs a dodge. The save cannot read the phase before #10. |
| A name that is in use (#9) | The save of a new account stops when the name is in use. A save of a known account keeps the name of its record. A name has 1 to 64 characters | Two rows with the same name cannot be told apart. The index has a size limit. |
| The PUUID call (#9) | `GET /riot-client-auth/v1/userinfo`, field `sub`. If that fails: `GET /rso-auth/v1/authorization`, field `subject` | The form of the answers is not proven. The two calls are read calls of `docs/riot-session.md` section 7. |
| The TLS code (#9) | `ureq` uses the TLS of Windows (the feature `native-tls-no-default`, which is `schannel`) | No second TLS package and no list of root certificates comes into the program. The app needs no root certificates, because it calls only the local API. |
| The basic authentication (#9) | The password of the lockfile goes in the user info of the URL, and `ureq` makes the header. The app refuses a password with a character that is not safe in a URL | No base64 package and no custom encoder. The URL does not go to a log or an error text. |
| A close with no answer (#9) | If the connection closes or the time ends during the close call, the save waits. It continues only when no client process runs and the lockfile is gone. If not, it stops and saves nothing | Riot Client can close the connection before it answers. A clean close removes the lockfile, a crash does not. A copy after a crash can be old. |
| The times and the limits of a save (#9) | 15 seconds for the exit of the clients, 5 seconds for one API call, a maximum of 256 files and 16 MiB for one save | The save has no forced stop, so it waits longer than the 8 seconds of the source. All values are data. |
| Milestones | M0 Foundations, M1 Switch core, M2 Tray app, M3 Daily use | The research comes first, because the session restore is not proven. |
| Hard limit: the secrets of Onar | An agent reads only the key names of the Riot session file, never the values | The values give access to the account of Onar. |
| Hard limit: live accounts | An agent does not stop Riot Client or a game, and does not switch the account, without an approval in the session | A match can be in progress. |
| Hard limit: the games | No code injection, no memory reads, no debugger, no input automation | The games run Vanguard. The same limit as in `bodex`. |
| Hard limit: cryptography | Reviewed packages and the Windows APIs only. No custom cipher and no custom key derivation | Rule 9 of #1. A custom cipher is a common cause of defects. |
| Tests with real accounts | Onar does each test with a real account. The agent writes the steps | The agent must not have the session data. |
| The switch test (#3, #10) | Onar did not do the test T2 by hand. The first switch between two real accounts with the app is that test. It is the acceptance test of #10 | The test by hand has many steps with sessions in plain text. The app does the same steps with the vault. |
| What a save contains | The full `Data` folder of Riot Client and the session file of the LoL client. See `docs/riot-session.md` section 2 | The save continues to work if Riot divides the session into more files. The plan of #9 can change this. |

## Onar decided (2026-12-16, the visual design)

| Topic | Decision | Reason |
|---|---|---|
| The design direction (#11) | The monochrome command panel. The full design is in `DESIGN.md` | Onar compared it with a second design in strong colours and selected this one. |
| The popup during a switch (#11, #12) | The popup stays open during a switch. Onar can close it easily at any time | The Windows Hello dialog takes the focus, so a close at the loss of the focus hides the progress. |
| Start with Windows (#11, #16) | The setting is in the menu of the tray icon | The app needs no settings window. |
| The typeface (#11) | Inter. The app contains the font files | Onar's choice. |
| A double click on the tray icon (#7, #11) | It opens the popup and keeps it open. This is the decision for now | A standalone window can come later. That is not confirmed. |

## Facts (2026-12-06)

| Fact | Source |
|---|---|
| Riot Client keeps its private settings in `%LOCALAPPDATA%\Riot Games\Riot Client\Data\RiotGamesPrivateSettings.yaml` | The PC of Onar. |
| On 2026-12-06 that file held only a device identifier (`rso-authenticator.tdid`) and no sign-in session, while Riot Client ran | The key names of the file. The research #3 finds out when the file holds a session. |
| A copy of the session file, moved out and put back, signs one account in with no password | The test T1 of Onar on 2026-12-06. See `docs/riot-session.md` section 13. |
| With a session, the session file has about 3,650 bytes and the key `psl.authorization.riot-client.refresh_token`. With no session it has 505 bytes | The key names and the sizes on the PC of Onar. No value was read. |
| The session file of the LoL client had 32 bytes and no session on 2026-12-06 | The key names and the size on the PC of Onar. |
| Windows Hello is available on the PC of Onar: `KeyCredentialManager.IsSupportedAsync` gives `True` | A query on the PC of Onar. |
| Rust 1.100 is installed. The .NET SDK is not installed | A query on the PC of Onar. |
