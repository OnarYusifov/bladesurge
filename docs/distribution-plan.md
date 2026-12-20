# Bladesurge: complete the app and distribute it to friends

Planning issue: [#30](https://github.com/OnarYusifov/bladesurge/issues/30).
Distribution parent: [#27](https://github.com/OnarYusifov/bladesurge/issues/27).
Interview and inspection date: 2026-12-17.
Code inspected: `main` at `9b51280`.

## 1. Status and authority

This document plans the complete application. It does not claim that the remaining features work.
Onar approved the product choices in the interview below.
Onar approved the sequence and the policies in section 15 on 2026-12-18.
Onar approved the new Figma screens in #31 on 2026-12-19.

The rules in issue #1 still apply. Onar merges PRs and publishes releases.
No agent may read a real session value or a production signing key.
Only people run tests with real Riot accounts.
This planning run changes documentation and issue records only.

The first distribution is for a small group of friends on Windows 11 x64.
The complete planned feature set is required before that distribution.
The first version is `0.1.0`. Version `1.0.0` follows successful acceptance and friends' testing.
Public distribution to everyone is a later release decision, not an automatic result of `1.0.0`.

## 2. Current evidence

| Part | Evidence | Remaining limit |
|---|---|---|
| Foundations and tray | Issues #2 through #7 are closed | Test a clean second PC before distribution |
| Windows Hello vault | #8; Onar's self-test passed | No reset UI yet |
| Save and switch | #9 and #10; real LoL, VALORANT, LoL switches passed | Recovery stops at the dead-session message |
| Popup | #12 and merged PR #28 | Dedicated focus, cancellation and open-game checks need a complete acceptance record |
| Account management | #13 and merged PR #29; Onar's five-step test passed | Automatic capture does not exist |
| Automated checks | PR #29 reports 441 tests and successful format, build and lint checks | These are reported results, not tests rerun during planning |
| App version | Workspace version is `0.0.0` | No distribution version workflow |
| Preferences and diagnostics | Constants exist; logging writes to standard error | No complete settings store, local log export or remote reporting |
| Installer and updates | No production implementation found | Proof and implementation are required |
| README at inspection | Said the popup had no accounts | Corrected in this planning PR; release instructions remain future work |

## 3. Interview decisions

The table records the final choices. Later answers replace earlier proposals.

| Question | Approved decision |
|---|---|
| Initial choice | Recovery uses option B: save the renewed session immediately and reopen Riot Client. Explain the restart in the popup |
| 1 A | Distribute to friends first; prepare for wider distribution later |
| 2 A | Use an installer for the current Windows user |
| 3 B | Check, download and install updates automatically when idle |
| 4 and 5 A | Auto capture has a setting, off by default. When enabled, show a restart notice and a defer action |
| 6 A | Generate names such as `Account 1`; users can rename them |
| 7 A | Use a public releases-only repository. Keep source private. Replaced on 2026-12-20: the source is public and the downloads go in this repo. See #49 |
| 8 A | Support Windows 11 on Intel/AMD 64-bit PCs first |
| 9 A | No paid Windows publisher signing for the friends-only release |
| 10 A | Put Settings inside the tray popup |
| 11 B | Keep local error logs and offer optional remote error reporting |
| 12 A | Install updates only when no game, LoL client or account operation is active |
| 13 A | Explain an inaccessible vault and offer a confirmed reset. No automatic reset or backup/export feature |
| 14 A | Uninstall asks whether to keep local data. Keep is the default |
| 15 A | Use only a free reporting tier. No paid overage |
| 16 A | Ask for Windows Hello before capture or recovery closes Riot Client |
| 17 A | Let users enable LoL settings protection with their current local settings |
| 18 A | Provide a short first-run checklist with prerequisite checks and optional settings |
| 19 A | Updates are enabled by default, can be disabled, and have a manual check action |
| 20 A | Use NSIS, `self_update` and signed archives. Prove the combination before integration |
| 21 B, then 24 A | Use hosted GlitchTip's free plan, not Sentry's hosted service |
| 22 A | Use one update channel. Start at `0.1.0`; use patch versions for fixes and minor versions for features |
| 23 A | Retain the previous version and restore it automatically after a failed startup check, when data formats are compatible |
| 25 A | Capture when enabled, then after observed manual sign-ins. App startup alone does not capture an existing sign-in |
| 26 A | Lock temporarily unlocked LoL settings before a normal quit. After a crash, restore the lock at the next app start |
| 27 A | Onar holds the release signing key and an encrypted offline backup. Sign locally and document rotation |

Existing decisions remain: Rust, GPUI, Windows Hello, local encrypted sessions, English, dark UI, two games and no password storage.
There is no password fallback, Vanguard operation, input automation or automatic Play action.
Capture never stops a game. Switching keeps the existing game-close confirmation rules.
The app still saves the outgoing saved account at every switch.
The active-account dot remains absent.
Startup with Windows stays off until enabled.

## 4. Work and dependencies

Each issue owns one PR. The distribution parent closes only after the release acceptance work is complete.
The planning PR closes #30 only.

| Order | Issue | Deliverable | Prerequisites |
|---|---|---|---|
| 1 | [#31](https://github.com/OnarYusifov/bladesurge/issues/31) | Complete Figma states and DESIGN.md | Review this plan |
| 1 | [#35](https://github.com/OnarYusifov/bladesurge/issues/35) | Installer, signature and rollback proof | Review this plan |
| 2 | [#32](https://github.com/OnarYusifov/bladesurge/issues/32) | Preferences, Settings and first-run checklist | #31 |
| 3 | [#15](https://github.com/OnarYusifov/bladesurge/issues/15) | Immediate recovery save and client restart | #31, #32 |
| 4 | [#33](https://github.com/OnarYusifov/bladesurge/issues/33) | Optional automatic capture | #15, #32 |
| 5 | [#14](https://github.com/OnarYusifov/bladesurge/issues/14) | Shared LoL settings protection | #31, #32 |
| 6 | [#16](https://github.com/OnarYusifov/bladesurge/issues/16) | Startup with Windows | #32; stable installed path from #35 |
| 7 | [#34](https://github.com/OnarYusifov/bladesurge/issues/34) | Vault error and confirmed reset flow | #31, #32 |
| 8 | [#38](https://github.com/OnarYusifov/bladesurge/issues/38) | Local diagnostics and GlitchTip opt-in | #31, #32; synthetic SDK proof |
| 9 | [#36](https://github.com/OnarYusifov/bladesurge/issues/36) | Per-user installer and uninstall | #35, #32, #14, #16 |
| 10 | [#39](https://github.com/OnarYusifov/bladesurge/issues/39) | Local release tooling, notices and help | #35, #36 |
| 11 | [#37](https://github.com/OnarYusifov/bladesurge/issues/37) | Production automatic updates and rollback | #35, #36, #39, #32, #31 |
| 12 | [#40](https://github.com/OnarYusifov/bladesurge/issues/40) | Complete acceptance on a second PC | All rows above |

The two first jobs are independent. This table does not authorize spawning agents or concurrent edits.
The next model can do them sequentially.
Milestone M4 Distribution groups the new distribution work. Existing M2 and M3 feature issues remain in their milestones.

## 5. Settings and first run

Use the same popup, theme, components and keyboard conventions.
Do not add a separate settings window.
The final position of the Settings entry and the new screen layouts belong to #31.

| Preference | Initial value | Owner |
|---|---|---|
| Start with Windows | Off | #16 |
| Auto capture | Off | #33 |
| Protect LoL settings | Off | #14 |
| Automatic updates | On | #37 |
| Send error reports | Off; separate explicit consent | #38 |

Preferences use a versioned, bounded, atomically written file.
Do not put a PUUID, Riot ID, account label, session value or vault key in it.
Keep a damaged file for diagnosis. Restore the defaults and tell the user.
Only automatic updates start on. Keep capture, reporting, startup and LoL protection off.
Updates preserve existing values and the user's consent.
Future formats must not be silently overwritten by an older app.

The setup checks Windows support, Windows Hello and the Riot installation.
It explains session storage, the restart needed for a save and the plain-text account labels.
It offers the optional preferences and manual account setup.
Missing Hello offers Windows settings and a retry. There is no password fallback.
Missing Riot Client gives a useful retry path without touching other installations.
A missing game must not prevent use of the other supported game.
Do not run a real unlock merely to draw the first-run screen.

## 6. Shared operation rules

Extend the existing named instance and account-operation locks.
One switch, capture, recovery save, reset or account change runs at a time.
An update installer must coordinate with those locks across processes.
Downloads and local-API reads must not block the UI thread.

Keep the vault key erased during sign-in waits, notices, deferrals and game waits.
Acquire it only for the bounded save or switch transaction.
Recheck the processes and account identity immediately before the first change.
Do not trust an earlier idle check after a Windows Hello prompt.
The Internet client must never reuse the loopback client's certificate exception.
All public HTTPS connections verify the server certificate.

A notice must state what will happen before the close.
Once the file transaction starts, do not offer a cancel that cannot safely work.
Messages must distinguish saved, not saved, client closed, client reopened and state not known.
Do not report a successful save as a failure merely because reopening failed.

## 7. Dead-session recovery: #15

Replace the old next-switch-save proposal. Immediate save is the selected behavior.

1. Detect a stable dead-session result after restoring the selected account.
2. Keep Riot Client at sign-in and erase the switch key and session buffers.
3. Wait for the user to sign in manually with Stay signed in.
4. Verify that the authenticated account is the expected account.
5. Explain the restart needed to save the renewed session.
6. Ask for Windows Hello before the close.
7. Acquire the operation lock and recheck identity, game state and the vault record.
8. Close Riot Client cleanly and wait for the confirmed exit.
9. Verify the saved file belongs to the expected account and contains a persistent session.
10. Replace the old record and write the vault atomically.
11. Erase the key and plaintext buffers on every exit path.
12. Reopen Riot Client at the originally selected game and verify the result.

The user presses Play. The app never enters the password or a second-factor code.
A prompt for a second factor keeps the manual sign-in wait active.
A wrong account changes no record and gives a correction action.
Cancel before the close leaves Riot Client open and saves nothing.
A dead-session row retains a Sign in action after cancellation.
The first vault can need two Hello gestures. Do not promise one gesture in that case.

Suggested notice text, subject to the design review:

> Bladesurge will restart Riot Client to save your new sign-in session.
> Windows Hello asks for your gesture before Riot Client closes.

Suggested progress text after the close starts:

> Restarting Riot Client
> Bladesurge is saving your session. Riot Client will reopen when the save finishes.

Apply the same unlock order to Add account. Reopen Riot Client at the home screen after a manual save.
If the save fails after a confirmed close, preserve the old vault and erase temporary data.
Try a safe restart. Report the two results separately.

## 8. Automatic capture: #33

Capture starts only when enabled.
Enabling it can capture the current sign-in once.
At later app starts, establish a baseline without capturing the existing sign-in.
Observe subsequent manual sign-ins through the existing local API.
Distinguish app-originated restart/switch activity from a manual sign-in.
Do not mistake transient API failure or reconnect for a new manual sign-in.

Show Save now and Defer during a 10-second countdown before Windows Hello.
Close or Esc during the countdown defers the save. After the write starts, closing only hides progress.
After a defer, cancellation or interruption by play, offer Save session. Do not retry automatically for that sign-in.
Use the same bounded transaction as recovery.
Inside the unlocked vault, match the PUUID and keep an existing label.
For a new account, allocate the next unused generated label, such as Account 1.
Never store a plaintext identity map merely to avoid the unlock.
Do not keep the key while monitoring sign-ins.

Defer when a game, LoL client or another account operation is active.
Disable cancels pending capture, but cannot tear down an active file write.
An account change invalidates pending work for the earlier account.
The app's own restart must not cause another capture.

The feature is automatic, but Windows Hello still requires a gesture.
The first vault can need more than one gesture.
It cannot capture sign-ins that occurred while Bladesurge was stopped.
It does not replace the outgoing-account save at each switch.

## 9. LoL settings and startup: #14 and #16

Use the user's current PersistedSettings.json and game.cfg after explicit opt-in.
Discover the installation through the existing install metadata.
The proof must confirm read-only behavior on the current client with Onar's test.
Do not create missing game files or replace their contents with guessed settings.
Use synthetic files for attribute and path tests.
Record which attributes the app owns so disable and uninstall can restore the prior state.

Temporary unlock remains active until League closes.
Normal app quit locks the files first and explains the result.
If the app crashes, the files can stay unlocked until the next Bladesurge start.
That limit is approved; do not claim a watcher runs after the app has stopped.
Recover a pending unlock marker before reporting Locked at the next start.
Handle denied writes and replaced files without falsely showing Locked.

Startup uses the current user's Run registry key, with no administrator rights.
Use the stable installed launcher path and correct quoting.
An update must not leave the entry pointing at a removed version.
Uninstall removes the startup entry whether local data stays or goes.
Startup must not cause a capture, Hello prompt or Riot Client restart by itself.

## 10. Vault errors and reset: #34

Offer retry for cancellation or temporary access failures.
Distinguish an unsupported future format from damage when possible.
A decrypt error alone does not prove that the Windows Hello key was lost.
Explain that reset removes saved sessions from Bladesurge and requires manual sign-in again.
Do not reset automatically after an update, reinstall or failed unlock.

Preserve the old encrypted vault until the user confirms the reset.
The replacement design must preserve it if preparation or the new Hello operation fails.
Reuse a valid existing Hello key where possible.
Do not delete a working key merely because a file cannot decrypt.
No backup/export or cross-PC vault transfer feature is planned.
Riot Client's current session is not deleted by the reset.

## 11. Installer: #36

NSIS installs for the current Windows user on Windows 11 x64.
The proof selects and records a stable install path separate from app data.
Use the existing app-data location unless the approved migration design changes it.
The package must work without Rust, build tools or a development checkout.
Include app version resources, the app icon, required fonts and legal notices.
Read game icons from the user's Riot installation; do not ship the Figma artwork.

Add the Windows uninstall entry and a Start menu entry.
Keep the vault and preferences during an upgrade, repair and reinstall.
Coordinate with the running app before replacing files.
Do not close Riot Client or a game as part of app installation.

Uninstall asks whether to keep or remove local data, with Keep selected.
Remove the startup entry in both cases.
Resolve the LoL attribute ownership before removing its management code.
Remove only app-owned paths and registry values.
Data removal never deletes Riot's session files or unrelated Windows Hello credentials.
The final uninstall design must specify app-key retention and cleanup explicitly.

There is no paid publisher certificate for this first release.
Test the actual Windows warnings on a clean PC.
Do not promise that warnings disappear or tell users to disable Windows protection.
If Windows blocks installation, record the result and obtain a distribution decision before release.

## 12. Signed automatic updates: #35 and #37

Use self_update with archive signatures, not a checksum-only update.
The selected package's current published documentation describes the signatures feature and Windows executable replacement.
The proof must pin a reviewed version and validate its exact behavior.
GitHub release tags alone are not the version authority.
The signed payload must bind the app, version, architecture and compatible data-format range.

Keep the public verification keys in reviewed release configuration.
They are not an editable user preference or an untrusted feed value.
The private key stays with Onar, outside the repo and agent context.
Checksums help users check the first installer, but they do not replace authenticated updates.
An independently communicated first-installer checksum or signature is part of the friends handoff.

Use one channel and reject ordinary downgrades.
Publish only Windows 11 x64 packages for this scope.
Keep downloads bounded and staged outside the vault directory.
Authenticate before extraction or execution; refuse traversal, reparse points and unexpected files.
Recheck the staged file before replacement to prevent a verification/replacement race.
Never put a private GitHub access token in the distributed application.

An update may download before the app is idle.
Install only after no game, LoL client or account operation is active.
Also avoid interrupting setup, editing, a Hello prompt or a recovery wait.
Acquire the cross-process operation lock and check again before replacement.
Only Bladesurge restarts. Riot Client is untouched.
Disabling updates must prevent unattended installation of an already staged package.

Retain the previous verified version until a bounded startup check succeeds.
The startup check must not require Hello, a network connection or a live Riot account.
Check the executable, configuration readability, instance ownership and basic tray initialization.
Delay destructive data changes until the health check commits the update.
If startup fails, the helper restores the previous version and reports the rollback.
Suppress automatic retries of that failed version.

Rollback restores the application, not an older vault over newer sessions.
The first release series must preserve the existing vault format and backward-compatible preferences.
An incompatible migration needs its own approved design and recovery path before it can ship.
Do not claim self_update supplies all health-check and rollback behavior automatically.
The synthetic proof must validate the helper, locks and recovery transaction on Windows.

Handle offline use, timeouts, interrupted downloads, rate limits, locked files and low disk space.
App functions remain usable when the update host is unavailable.
Offer Check for updates and show the installed version, update state and last useful error.
The final UI distinguishes download, waiting for idle, installation, success and rollback.

## 13. Diagnostics and GlitchTip: #38

Use hosted GlitchTip's free plan. Do not use Sentry's hosted service.
A compatible Sentry Rust SDK is permitted as the transport library, subject to a synthetic compatibility proof.
The selected service currently lists 1,000 monthly events and 30-day retention on its free plan.
Recheck those limits before setup. No paid tier or overage is authorized.

Reporting is off until explicit consent.
The app must work normally without a reporting account or service connection.
Disable sends when consent is revoked and remove queued reports.
Keep queues, logs and retries bounded.
Apply rate limiting and deduplication before events reach the service.

Use an allowlist, not a broad capture followed by guessed redaction.
Allowed proposals are error codes, app version, Windows version and sanitized stack symbols.
The final allowlist needs security review before rollout.
Exclude raw panic/error text, account labels, PUUIDs, paths, command lines and environment values.
Exclude vault content, keys, API bodies, attachments and memory dumps.
Disable automatic breadcrumbs, tracing, profiling and user/session tracking.

Apply filtering before local storage, export and network serialization.
Test using synthetic canary values in every prohibited field.
Inspect the actual serialized payload with a fake transport before enabling real reporting.
Native crashes may have only a generic unexpected-exit record without memory dumps.
Do not imply that this restricted reporting captures every native crash stack.
The privacy text must disclose the service and ordinary network metadata, including source IP exposure.

Local logs use the same safe schema and bounded retention.
Export is user initiated and inspectable before sharing.
Never attach a vault, Riot session file or Windows Hello data to a support report.

## 14. Release tooling and compatibility review: #39

Keep local builds and checks. GitHub Actions runs the checks only (#52). No automatic publication is added.
Onar reviews and publishes each release.
Scripts may prepare and verify assets, but agents must not publish them.

One version source drives Cargo, Windows metadata, installer, update payload and the UI.
Record the source commit, lockfile, compiler, package versions, hashes and test results for each build.
Reject missing signing inputs and failed checks.
The real private key never appears in a tool result, environment dump or command log.
Document local signing, an encrypted offline backup, rotation and compromise response.
Prove rotation with synthetic keys before using it in production.

Audit the actual shipped dependency graph, not just GPUI's top-level licence.
Include notices for Inter, Lucide, Rust dependencies and the selected installer/update tools.
Keep the private Figma file private because it contains Riot artwork.
Review current Riot terms, local-API restrictions and branding before distribution.
Technical compatibility is not evidence that Riot approves the application.
Record unresolved policy or licensing findings for Onar; do not silently waive them.

Update README, setup instructions, recovery help, the privacy notice and changelog.
Provide a support route and explain which reports are safe to share.
Create the GlitchTip project during implementation, not during this planning run. The downloads go in this repo (#49), so no releases-only repository is necessary.
Onar supplies service consent and the production key outside the agent context.
No paid service is necessary for the agreed first distribution.

## 15. Design review and decisions

Onar reviewed all 13 proposals on 2026-12-18 and approved the full issue order.
See [#42](https://github.com/OnarYusifov/bladesurge/issues/42) and the [decision log](decisions.md).
These decisions replace earlier proposals in this plan.
Onar approved all new screens in #31 on 2026-12-19. Test the implemented screens in #40.

| Detail | Decision |
|---|---|
| Settings | Keep Add account on the left. Group the Lucide gear and Quit on the right, with the gear first. Use Back inside the popup. See #31. |
| Capture notice | Outside play, show a 10-second countdown before Windows Hello. Offer Defer and Save now. See #31 and #33. |
| Close the notice | Close or Esc during the countdown defers the save. After the save starts, closing the popup only hides progress. See #33. |
| Manual retry | After Defer or a cancelled gesture, wait for Save session. Resume automatic capture on the next manual sign-in. See #33. |
| Play prevents capture | If a game or the LoL client prevents capture, wait for Save session. Do not start another countdown for that sign-in. See #33. |
| Reopen after capture | Open the Riot Client home screen after an ordinary capture. Keep the selected game for recovery. See #15 and #33. |
| Add account | Ask for Windows Hello before closing Riot Client. After a successful save, reopen Riot Client at the home screen. See #15. |
| Save failure | Keep the previous vault. Erase the temporary data. Try to reopen Riot Client safely after a confirmed close. Show both results separately. See #15. |
| First start | Require a supported Windows version, Windows Hello, Riot Client and at least one supported game. Only optional choices can wait. See #32. |
| Damaged preferences | Keep the damaged file for diagnosis. Restore the defaults automatically and tell the user. Only automatic updates start on. See #32. |
| Uninstall | Keep the Bladesurge key with retained data. Remove only that key when the user confirms Remove data. See #34 and #36. |
| Disable LoL protection | Restore only the read-only attributes that Bladesurge changed. Preserve the user's original settings. See #14. |
| Shared LoL settings | Explain that all accounts share the files. Do not record a source account. Show a short warning about unsaved changes at lock. See #14 and #31. |
| LoL files | Protect only `PersistedSettings.json` and `game.cfg`. Test both files across accounts. Leave `input.ini` alone. See #14. |
| Failed update | Allow 30 seconds for startup without vault access or migration. Restore the previous compatible app automatically on failure. Tell the user. Block automatic retries of that version. See #35 and #37. |

Keep future file formats intact. Only a damaged preferences file triggers the default reset.
Keep durations, limits, paths and labels in data.
Ask Onar about new flows, trust changes and package substitutions.
The proof cannot weaken signature verification or rollback.

## 16. Acceptance matrix

Each row needs a recorded pass/fail and evidence in #40.
Use synthetic files and test keys for destructive and update-failure tests.
People perform the real-account checks and report sanitized results.

| Area | Required cases | Evidence |
|---|---|---|
| Build | Format, debug build, tests, lint, release build | Local command results tied to the release commit |
| Clean install | Standard user; no developer tools; spaces/non-ASCII path; only one supported game installed | Second Windows 11 x64 PC |
| Setup | Require Windows 11 x64, Hello, Riot Client and one supported game. Test retry, existing vault and skipped options. Only automatic updates start on. | Synthetic UI plus manual PC check |
| Accounts | Add two accounts, duplicate name, rename, remove, cancelled gesture | Core/UI tests and Onar's real test |
| Switch | Both games, save outgoing account, cancel, open game, champion select, unknown phase | Fakes and Onar's real test |
| Recovery | Dead session, wrong account, second factor, no persistent session, cancel, save/reopen | Fakes and one real dead-session test |
| Capture | Enable once, manual sign-in, generated label, existing label, startup baseline, own restart ignored | State-machine tests and real-client check |
| Capture failures | Defer, disable, race with game start/account change, failed close/write/reopen | Fakes; no repeated prompts or wrong record |
| LoL settings | Opt-in, unlock, game exit, normal quit, crash/restart, missing file, denied attribute change | Synthetic files and two-account user check |
| Startup | Enable, disable, reboot, reinstall, update, second process | Registry tests and real Windows sign-in |
| Vault reset | Missing key, damaged/future file, cancel, failed replacement, re-add | Synthetic vault and safe user test |
| UI | Approved screens; 100/125/150/200 percent scale; work-area bounds; keyboard; focus; Hello foreground | Screenshots and manual observations |
| Logs/reports | Canary secrets absent; opt-out; revoke; offline; quota; duplicate error storm | Intercepted synthetic payloads and local exports |
| Update authenticity | Unsigned, wrong key, modified archive, replay, wrong product/version/architecture, unsafe path | Synthetic signed artifacts |
| Update timing | Game, LoL client, capture, recovery, Hello, settings edit, disable after download | Process/state fakes and Windows integration |
| Update recovery | Two upgrades, failed start, locked binary, no disk space, kill/power-loss simulation | Isolated install; old app and data survive |
| Data compatibility | Existing vault opens after upgrade and permitted rollback; no stale-vault restore | Synthetic fixtures and real normal upgrade |
| Uninstall | Keep data, remove data, startup cleanup, settings attribute cleanup, reinstall | Isolated install and second PC |
| Distribution | Notices, Riot review, private-source boundary, signed assets, first-installer authentication | Release checklist and Onar's review |

No test reads a real token into agent context.
Do not use a debugger or memory dump with live Riot sessions.
A merged PR does not replace acceptance evidence.
An unknown result is not a pass.

## 17. Release gates

1. Onar approved the plan and section 15 on 2026-12-18. See #42.
2. Onar approved the Figma screens in #31 on 2026-12-19.
3. The distribution proof #35 passes without weakening the security requirements.
4. Each feature PR passes its tests and Onar's review.
5. The privacy, licence and Riot compatibility reviews have no unresolved release blocker.
6. The complete acceptance matrix passes on a second PC.
7. Onar reviews the exact installer, update archive, hashes and release notes.
8. Onar publishes `0.1.0` as a release in this repo (#49) and shares it with friends.
9. Friends' feedback and complete acceptance support the later `1.0.0` decision.

The goal of this planning run ends with a complete, reviewable plan and handoff.
The application and first release remain future work.

## 18. Research sources and proof limits

- [NSIS per-user installation](https://nsis.sourceforge.io/Docs/MultiUser/Readme.html): supports current-user installation and related uninstall behavior.
- [self_update documentation](https://docs.rs/self_update/latest/self_update/): describes signed archives, GitHub sources and executable replacement. This does not prove the full app rollback design.
- [Microsoft SmartScreen guidance](https://learn.microsoft.com/en-us/windows/apps/package-and-deploy/smartscreen-reputation): publisher signing does not guarantee an immediate warning-free install.
- [GlitchTip plans](https://glitchtip.com/): the free hosted plan lists 1,000 monthly events and 30-day retention at the inspection date.
- [GlitchTip SDK support](https://beta.glitchtip.com/sdkdocs/): lists Rust and Sentry-compatible SDK support. The exact SDK version still needs a proof.
- [Sentry Rust filtering](https://docs.sentry.io/platforms/rust/configuration/filtering/): supports client-side filtering. Inspect payloads rather than trusting defaults.
- [Sentry native crash reporting](https://docs.sentry.io/platforms/rust/native-crash-reporting/): uses minidumps that can contain sensitive memory. That integration is excluded.

The planning run did not install these packages, create service accounts or test a production update.
