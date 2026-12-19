# Figma audit for distribution

Inspected on 2026-12-17 for planning issue #30.
File: [Bladesurge](https://www.figma.com/design/iWBw2WiiyEH4l4ctpraV0t/).
The inspection was read-only. No design nodes, components or variables changed.

## 1. Inspection evidence

The Figma session was `918b0a1a-a35a-4371-bf38-28d54dcf2ea4`.
The tool returned three pages:

| Page | Node | Inspection |
|---|---|---|
| Screens | `0:1` | All nine top-level groups and their named examples |
| Components | `4:4` | All 13 component sets, 80 variants and nine standalone icons |
| Foundations | `4:5` | Foundation frame `8:1940`; colour, text, size and motion labels |

There are 41 named screen/state examples outside the desktop introduction.
The desktop introduction is a separate group.
The audit inventoried all groups, but did not take a screenshot of every example.

The following examples were inspected as rendered screenshots and as text:

| Example | Link | Result |
|---|---|---|
| Three accounts | [8:7](https://www.figma.com/design/iWBw2WiiyEH4l4ctpraV0t/?node-id=8-7) | Existing dense panel, three account rows, game buttons, settings lock row and footer |
| The sign-in is done | [8:1132](https://www.figma.com/design/iWBw2WiiyEH4l4ctpraV0t/?node-id=8-1132) | Old recovery prompt; Save session and Cancel |
| The vault does not open | [8:1041](https://www.figma.com/design/iWBw2WiiyEH4l4ctpraV0t/?node-id=8-1041) | Existing generic error; Try again and Close; no reset flow |
| LoL settings unlocked | [8:228](https://www.figma.com/design/iWBw2WiiyEH4l4ctpraV0t/?node-id=8-228) | Existing temporary-unlock status and toggle |

Text inspection also covered switch steps, Add account, save progress, saved result and missing Windows Hello.
Only synthetic account names appeared in these examples.
The screenshots contain Riot artwork. Do not copy them into the source or public releases repository.

## 2. Existing screen groups

| Group | Root | Named examples |
|---|---|---|
| 00 In the taskbar | `8:1658` | Desktop and popup context |
| 01 Account list | `8:2` | Three accounts, pointer, focus, unlocked settings, many accounts, no accounts |
| 02 Switch | `8:436` | Four steps, done, closed during a switch |
| 03 Questions before the switch | `8:760` | Game open, champion select, unsaved account, Stay signed in off, refused session |
| 04 Problems during the switch | `8:875` | Cancelled unlock, failed close/restore, wrong account, no answer, vault error, Hello unavailable |
| 05 Dead session | `8:1101` | Found at a switch, sign-in done, wrong account, row after cancellation |
| 06 Add an account | `8:1252` | Name entry, duplicate name, no sign-in, LoL client open, save progress, saved |
| 07 Change an account | `8:1444` | Row menu, rename, remove |
| 08 Tray icon and menu | `8:1682` | Normal, busy, attention, native menu |

## 3. Reusable design system

The existing design agrees with the selected direction: dark only, dense and monochrome.
The app popup is 320 pixels wide.
Use the existing neutral palette, red error colour, Inter text and compact controls.
Do not introduce a separate settings window or eyebrow text.
The account list has no active-account dot.

| Reusable set | Node | Variants |
|---|---|---|
| Game icon | `5:59` | 4 |
| Game button | `5:97` | 12 |
| Button | `5:199` | 20 |
| Icon button | `5:221` | 4 |
| Toggle | `6:39` | 6 |
| Text field | `6:62` | 4 |
| Account row | `6:134` | 6 |
| LoL settings row | `6:151` | 3 |
| Popup header | `6:165` | 3 |
| Popup footer | `6:233` | 6 |
| Prompt | `6:287` | 3 |
| Account menu | `6:331` | 3 |
| Tray icon | `6:359` | 6 |

The nine icons are plus, more, check, alert, pencil, trash, spinner, mark and close.
The existing collection has no standalone Settings or Back icon in its top-level inventory.
The design job must select the navigation treatment rather than invent it during coding.

Observed foundations include:

- Panel `#1A1B1E`, primary text `#ECEEF1`, muted text `#91959E`, error text `#F58478`.
- Title, name and body text at 13/20; small text at 12/16.
- Account rows at 36 pixels; game buttons at 28 by 28 pixels.
- Popup corners at 8 pixels; control corners at 4 pixels.
- Motion values of 0, 80, 160 and 900 milliseconds.

These are observed labels. This audit does not claim that every instance has correct variable bindings.
The design job must check bindings when it creates or changes components.

## 4. Corrections to existing screens

### Switch step names, not visible order

Frame `8:441` is named Step 1: close, but its visible heading says Step 1: unlock.
Its footer says Use your Windows Hello gesture.
Frame `8:516` is named Step 2: unlock, but its visible heading says Step 2: close.
Its footer says Riot Client closes.
The visible order is correct. Rename the frames without reversing their content.

### Recovery sequence

Frame `8:1132` says Riot Client closes before Windows Hello.
It also asks the user to select Save session.
The approved recovery now explains an immediate save and restart, with Hello before the close.
Add the pre-close notice, Hello wait, save progress, reopen progress and verified result.
Add separate failed-save and saved-but-reopen-failed states.

Keep the wrong-account screen `8:1158` and cancelled row `8:1188` as starting points.
Add the manual second-factor wait and the absence of a persistent session.
Do not put password or second-factor entry fields in Bladesurge.

### Add account

Frame `8:1257` still describes close before Hello.
That matches the current manual save behavior, not the new capture/recovery behavior.
Onar has not explicitly changed manual Add account's close and reopen policy.
Resolve this consistency question in #31 before changing that screen or code.
Frame `8:1364` correctly acknowledges two gestures for the first vault.
Preserve that case in the new automatic capture and setup flows.

### Vault failures

Frame `8:1041` gives a useful generic error but has no confirmed reset route.
Add the explanation, explicit confirmation, reset progress, failure and empty-vault result.
Do not equate every decrypt error with a lost key.
Retain the Hello setup action from `8:1071`.

### LoL settings

Frame `8:228` shows the selected temporary-unlock behavior.
Add opt-in, unavailable files, failed lock, normal-quit relock and crash-recovery states.
The UI must not claim Locked before both required file operations succeed.

## 5. Missing screen inventory for #31

| Feature | Required states |
|---|---|
| Settings | Entry and back navigation; five preferences; disabled/busy controls; save failure |
| First run | Prerequisite checks; missing Riot/Hello; retry; optional choices; ready; existing installation |
| Capture | Restart notice; defer; Hello; busy/deferred-for-play; save; reopen; generated label; cancelled; failure |
| Recovery | Dead session; manual sign-in and second factor; wrong account; notice; Hello; save; reopen; partial success |
| LoL settings | Disabled; opt-in explanation; locked; temporary unlock; missing files; error; relock on quit/start |
| Updates | Installed version; checking; current; downloading; waiting for idle; installing; updated; failed; rolled back |
| Updates disabled | Manual check and explicit install path; no unattended install of an already staged package |
| Diagnostics | Reporting opt-in; disclosure; opt-out; local report preview/export; service unavailable |
| Vault reset | Cause not known; retry; lost-key explanation; confirmation; progress; failure; empty vault |
| Installer/uninstall | First-run entry; running app; keep/remove choice with Keep selected; completion/error |
| Help/about | Version; update state; privacy; notices; safe support instructions |

Installer screens can use native NSIS controls.
The app screens stay inside the existing popup.
The detailed layout and navigation are not approved merely because this inventory exists.

## 6. Design acceptance

1. Link each required state to a frame or an explicit reuse of an existing component.
2. Use synthetic names and no personal account information.
3. Keep the existing tokens and variants unless Onar approves a change.
4. Define focus loss, close, Esc, back navigation and cancellation for each flow.
5. Show which notices can open automatically and when they defer during play.
6. Show two gestures for the first vault where necessary.
7. Check text wrapping, work-area limits and keyboard focus.
8. Inspect the new screens as screenshots at their actual size.
9. Obtain Onar's visual approval before their implementation.
10. Update DESIGN.md and the issue with the final node links and decisions.

Read the relevant Figma skills before the next tool calls.
Use the design-to-code skill before get_design_context or implementation from Figma.
The original audit covered inspection only.

## 7. Review of the distribution screens (#31, 2026-12-18)

This review updates the original inventory above.
The [review record](https://github.com/OnarYusifov/bladesurge/issues/31#issuecomment-7824087046) lists the proposed actions.
Onar approved all new Figma screens on 2026-12-19. The Windows tests remain open in #40.

The private Screens page contains 86 new examples.
Each link opens an editable frame. Keep the rendered views in Figma because the file contains Riot artwork.
Use the outer captions for review only. The app shows only the popup.

| Group | Frames |
|---|---|
| [09 Settings](https://www.figma.com/design/iWBw2WiiyEH4l4ctpraV0t/?node-id=43-1928) | [Settings](https://www.figma.com/design/iWBw2WiiyEH4l4ctpraV0t/?node-id=43-1937), [Saving](https://www.figma.com/design/iWBw2WiiyEH4l4ctpraV0t/?node-id=43-2029), [Save failed](https://www.figma.com/design/iWBw2WiiyEH4l4ctpraV0t/?node-id=43-2121), [Defaults restored](https://www.figma.com/design/iWBw2WiiyEH4l4ctpraV0t/?node-id=43-2184), [Newer settings](https://www.figma.com/design/iWBw2WiiyEH4l4ctpraV0t/?node-id=43-2244), [Startup failed](https://www.figma.com/design/iWBw2WiiyEH4l4ctpraV0t/?node-id=43-2307), [Capture on](https://www.figma.com/design/iWBw2WiiyEH4l4ctpraV0t/?node-id=43-2370), [Capture off](https://www.figma.com/design/iWBw2WiiyEH4l4ctpraV0t/?node-id=43-2429) |
| [10 First start](https://www.figma.com/design/iWBw2WiiyEH4l4ctpraV0t/?node-id=43-2493) | [Checking](https://www.figma.com/design/iWBw2WiiyEH4l4ctpraV0t/?node-id=43-2502), [Windows Hello missing](https://www.figma.com/design/iWBw2WiiyEH4l4ctpraV0t/?node-id=43-2563), [Riot Client missing](https://www.figma.com/design/iWBw2WiiyEH4l4ctpraV0t/?node-id=43-2638), [Game missing](https://www.figma.com/design/iWBw2WiiyEH4l4ctpraV0t/?node-id=43-2701), [Unsupported PC](https://www.figma.com/design/iWBw2WiiyEH4l4ctpraV0t/?node-id=43-2765), [Ready](https://www.figma.com/design/iWBw2WiiyEH4l4ctpraV0t/?node-id=43-2828), [Account privacy](https://www.figma.com/design/iWBw2WiiyEH4l4ctpraV0t/?node-id=43-2896), [Optional choices](https://www.figma.com/design/iWBw2WiiyEH4l4ctpraV0t/?node-id=43-2955), [Complete](https://www.figma.com/design/iWBw2WiiyEH4l4ctpraV0t/?node-id=43-3036), [Existing vault](https://www.figma.com/design/iWBw2WiiyEH4l4ctpraV0t/?node-id=43-3095), [One game installed](https://www.figma.com/design/iWBw2WiiyEH4l4ctpraV0t/?node-id=43-3154) |
| [11 Automatic capture](https://www.figma.com/design/iWBw2WiiyEH4l4ctpraV0t/?node-id=43-3213) | [Restart notice](https://www.figma.com/design/iWBw2WiiyEH4l4ctpraV0t/?node-id=43-3222), [First vault](https://www.figma.com/design/iWBw2WiiyEH4l4ctpraV0t/?node-id=43-3281), [Unlock](https://www.figma.com/design/iWBw2WiiyEH4l4ctpraV0t/?node-id=43-3340), [Deferred](https://www.figma.com/design/iWBw2WiiyEH4l4ctpraV0t/?node-id=43-3399), [Game open](https://www.figma.com/design/iWBw2WiiyEH4l4ctpraV0t/?node-id=43-3459), [Busy](https://www.figma.com/design/iWBw2WiiyEH4l4ctpraV0t/?node-id=43-3518), [Cancelled](https://www.figma.com/design/iWBw2WiiyEH4l4ctpraV0t/?node-id=43-3577), [Sign-in changed](https://www.figma.com/design/iWBw2WiiyEH4l4ctpraV0t/?node-id=43-3636), [New account](https://www.figma.com/design/iWBw2WiiyEH4l4ctpraV0t/?node-id=43-3696), [Existing account](https://www.figma.com/design/iWBw2WiiyEH4l4ctpraV0t/?node-id=43-3755), [Pending save](https://www.figma.com/design/iWBw2WiiyEH4l4ctpraV0t/?node-id=43-7353) |
| [12 Recovery and save](https://www.figma.com/design/iWBw2WiiyEH4l4ctpraV0t/?node-id=43-3810) | [Second factor](https://www.figma.com/design/iWBw2WiiyEH4l4ctpraV0t/?node-id=43-3819), [Stay signed in off](https://www.figma.com/design/iWBw2WiiyEH4l4ctpraV0t/?node-id=43-3878), [Game started](https://www.figma.com/design/iWBw2WiiyEH4l4ctpraV0t/?node-id=43-3941), [Close failed](https://www.figma.com/design/iWBw2WiiyEH4l4ctpraV0t/?node-id=43-4004), [Saving](https://www.figma.com/design/iWBw2WiiyEH4l4ctpraV0t/?node-id=43-4068), [Reopen](https://www.figma.com/design/iWBw2WiiyEH4l4ctpraV0t/?node-id=43-4127), [Recovery complete](https://www.figma.com/design/iWBw2WiiyEH4l4ctpraV0t/?node-id=43-4186), [Reopen failed](https://www.figma.com/design/iWBw2WiiyEH4l4ctpraV0t/?node-id=43-4245), [Write failed](https://www.figma.com/design/iWBw2WiiyEH4l4ctpraV0t/?node-id=43-4309), [Both failed](https://www.figma.com/design/iWBw2WiiyEH4l4ctpraV0t/?node-id=43-4372), [Reopen unknown](https://www.figma.com/design/iWBw2WiiyEH4l4ctpraV0t/?node-id=43-4435), [Sign-in timed out](https://www.figma.com/design/iWBw2WiiyEH4l4ctpraV0t/?node-id=43-4498) |
| [13 LoL settings](https://www.figma.com/design/iWBw2WiiyEH4l4ctpraV0t/?node-id=43-4573) | [Protection off](https://www.figma.com/design/iWBw2WiiyEH4l4ctpraV0t/?node-id=43-4582), [Lock notice](https://www.figma.com/design/iWBw2WiiyEH4l4ctpraV0t/?node-id=43-4641), [Missing files](https://www.figma.com/design/iWBw2WiiyEH4l4ctpraV0t/?node-id=43-4718), [Lock failed](https://www.figma.com/design/iWBw2WiiyEH4l4ctpraV0t/?node-id=43-4781), [Relock before quit](https://www.figma.com/design/iWBw2WiiyEH4l4ctpraV0t/?node-id=43-4845), [After a crash](https://www.figma.com/design/iWBw2WiiyEH4l4ctpraV0t/?node-id=43-4904), [Disable protection](https://www.figma.com/design/iWBw2WiiyEH4l4ctpraV0t/?node-id=43-4963), [Game open](https://www.figma.com/design/iWBw2WiiyEH4l4ctpraV0t/?node-id=43-5022) |
| [14 Updates](https://www.figma.com/design/iWBw2WiiyEH4l4ctpraV0t/?node-id=43-5102) | [Manual check](https://www.figma.com/design/iWBw2WiiyEH4l4ctpraV0t/?node-id=43-5111), [Checking](https://www.figma.com/design/iWBw2WiiyEH4l4ctpraV0t/?node-id=43-5170), [Current](https://www.figma.com/design/iWBw2WiiyEH4l4ctpraV0t/?node-id=43-5229), [Manual install](https://www.figma.com/design/iWBw2WiiyEH4l4ctpraV0t/?node-id=43-5288), [Download](https://www.figma.com/design/iWBw2WiiyEH4l4ctpraV0t/?node-id=43-5348), [Waiting](https://www.figma.com/design/iWBw2WiiyEH4l4ctpraV0t/?node-id=43-5407), [Install](https://www.figma.com/design/iWBw2WiiyEH4l4ctpraV0t/?node-id=43-5466), [Complete](https://www.figma.com/design/iWBw2WiiyEH4l4ctpraV0t/?node-id=43-5525), [Offline](https://www.figma.com/design/iWBw2WiiyEH4l4ctpraV0t/?node-id=43-5585), [Verification failed](https://www.figma.com/design/iWBw2WiiyEH4l4ctpraV0t/?node-id=43-5648), [Rollback](https://www.figma.com/design/iWBw2WiiyEH4l4ctpraV0t/?node-id=43-5711), [Startup check](https://www.figma.com/design/iWBw2WiiyEH4l4ctpraV0t/?node-id=43-5774) |
| [15 Diagnostics and help](https://www.figma.com/design/iWBw2WiiyEH4l4ctpraV0t/?node-id=43-5829) | [Diagnostics](https://www.figma.com/design/iWBw2WiiyEH4l4ctpraV0t/?node-id=43-5838), [Consent](https://www.figma.com/design/iWBw2WiiyEH4l4ctpraV0t/?node-id=43-5897), [Turn off](https://www.figma.com/design/iWBw2WiiyEH4l4ctpraV0t/?node-id=43-5956), [Local preview](https://www.figma.com/design/iWBw2WiiyEH4l4ctpraV0t/?node-id=43-6015), [Export complete](https://www.figma.com/design/iWBw2WiiyEH4l4ctpraV0t/?node-id=43-6075), [Service offline](https://www.figma.com/design/iWBw2WiiyEH4l4ctpraV0t/?node-id=43-6134), [Help](https://www.figma.com/design/iWBw2WiiyEH4l4ctpraV0t/?node-id=43-6197), [Privacy](https://www.figma.com/design/iWBw2WiiyEH4l4ctpraV0t/?node-id=43-6256) |
| [16 Vault access](https://www.figma.com/design/iWBw2WiiyEH4l4ctpraV0t/?node-id=43-6311) | [Access failed](https://www.figma.com/design/iWBw2WiiyEH4l4ctpraV0t/?node-id=43-6320), [Key missing](https://www.figma.com/design/iWBw2WiiyEH4l4ctpraV0t/?node-id=43-6383), [Newer format](https://www.figma.com/design/iWBw2WiiyEH4l4ctpraV0t/?node-id=43-6446), [Explanation](https://www.figma.com/design/iWBw2WiiyEH4l4ctpraV0t/?node-id=43-6509), [Confirmation](https://www.figma.com/design/iWBw2WiiyEH4l4ctpraV0t/?node-id=43-6569), [Reset in progress](https://www.figma.com/design/iWBw2WiiyEH4l4ctpraV0t/?node-id=43-6634), [Reset failed](https://www.figma.com/design/iWBw2WiiyEH4l4ctpraV0t/?node-id=43-6693), [Empty vault](https://www.figma.com/design/iWBw2WiiyEH4l4ctpraV0t/?node-id=43-6756) |
| [17 Installation and removal](https://www.figma.com/design/iWBw2WiiyEH4l4ctpraV0t/?node-id=43-6811) | [Install](https://www.figma.com/design/iWBw2WiiyEH4l4ctpraV0t/?node-id=43-6820), [App in use](https://www.figma.com/design/iWBw2WiiyEH4l4ctpraV0t/?node-id=43-6879), [Repair](https://www.figma.com/design/iWBw2WiiyEH4l4ctpraV0t/?node-id=43-6938), [Installed](https://www.figma.com/design/iWBw2WiiyEH4l4ctpraV0t/?node-id=43-6997), [Keep or remove](https://www.figma.com/design/iWBw2WiiyEH4l4ctpraV0t/?node-id=43-7057), [Confirm removal](https://www.figma.com/design/iWBw2WiiyEH4l4ctpraV0t/?node-id=43-7116), [Cleanup failed](https://www.figma.com/design/iWBw2WiiyEH4l4ctpraV0t/?node-id=43-7179), [Removed](https://www.figma.com/design/iWBw2WiiyEH4l4ctpraV0t/?node-id=43-7242) |

### Updated examples and reuse

- [Action footer](https://www.figma.com/design/iWBw2WiiyEH4l4ctpraV0t/?node-id=6-167) uses the [Lucide gear](https://www.figma.com/design/iWBw2WiiyEH4l4ctpraV0t/?node-id=40-1318) with the existing icon button. Its accessible name is Settings.
- [Account list](https://www.figma.com/design/iWBw2WiiyEH4l4ctpraV0t/?node-id=8-82) and [empty list](https://www.figma.com/design/iWBw2WiiyEH4l4ctpraV0t/?node-id=8-435) use the same footer. Keep Add account on the left. Group the gear and Quit on the right.
- [Unlock](https://www.figma.com/design/iWBw2WiiyEH4l4ctpraV0t/?node-id=8-441) and [close](https://www.figma.com/design/iWBw2WiiyEH4l4ctpraV0t/?node-id=8-516) have corrected frame names. The visible switch order stays the same.
- [Recovery notice](https://www.figma.com/design/iWBw2WiiyEH4l4ctpraV0t/?node-id=8-1132) replaces the old save question. Reuse [wrong account](https://www.figma.com/design/iWBw2WiiyEH4l4ctpraV0t/?node-id=8-1158) and the [cancelled row](https://www.figma.com/design/iWBw2WiiyEH4l4ctpraV0t/?node-id=8-1188).
- [Add account](https://www.figma.com/design/iWBw2WiiyEH4l4ctpraV0t/?node-id=8-1257) and its duplicate-name state explain the restart. [First unlock](https://www.figma.com/design/iWBw2WiiyEH4l4ctpraV0t/?node-id=8-1364) shows the first of two gestures. Use the same step for the second gesture.
- Use group 12 for progress and failures during manual saves, capture and recovery. Vary the title and the launch target.
- Reuse the [temporary unlock](https://www.figma.com/design/iWBw2WiiyEH4l4ctpraV0t/?node-id=8-228) and [Hello setup](https://www.figma.com/design/iWBw2WiiyEH4l4ctpraV0t/?node-id=8-1071) states. A changed path or a partial lock uses Lock failed.
- Use Cancelled from group 11 for a cancelled save. For a cancelled reset, return to Access failed with the old vault intact.
- Use Removed from group 17 for both outcomes. After removal of data, show “Bladesurge removed your local data and its key.”
- Use the problem prompt for an installation error. Explain the failed step. Offer Try again and Cancel. Never advise users to disable Windows protection.

### Checks

I inspected the Figma screenshots of groups 09 through 17 at actual size.
I also inspected Settings at 125 percent, the pending save at 150 percent and the lock notice at 200 percent.
I checked the updated footer on the full and empty lists and checked the corrected instructions on both setup screens.
All 86 examples use Inter and a 320-pixel width. The final layer check found no text outside its parent.
The panels contain 593 component instances and 475 text layers. No complete panel uses a screenshot as its content.
The largest popup is 321 pixels high. On smaller work areas, scroll the body and keep the header and actions visible.

Actual Windows display scales, work areas, focus order and the foreground Hello dialog still need the running app.
Record those results in #40. The installer examples show the text and choices. Check the native controls in #36.
