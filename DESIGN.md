# Bladesurge: design

This file is the visual design of the tray popup and the tray icon. Onar selected it on 2026-12-16 (#11). The words come from `docs/glossary.md`.

This document includes the approved distribution screens from #31.
See [the distribution plan](docs/distribution-plan.md) and [the Figma audit](docs/figma-distribution-audit.md).
Onar chose the behavior in #42 on 2026-12-18. He approved all new Figma screens in #31 on 2026-12-19.
In particular, recovery now saves immediately, asks for Hello before the close, and reopens Riot Client.
Settings stay inside the popup. There is no separate settings window.

The drawings are in the [Figma file](https://www.figma.com/design/iWBw2WiiyEH4l4ctpraV0t/) of Onar: the pages Screens, Components and Foundations. The file holds artwork of Riot, so it stays private. If this file and Figma are different, ask Onar.

## 1. The idea

- A command panel: dark only, dense, one neutral palette.
- Colour has two jobs. The game icon gets its colour under the pointer or with the focus. Red shows a problem or erases data.
- No eyebrow text. No decoration. No settings window.
- The mark is two blades that pass each other. One account goes out, one account comes in.

## 2. Colour

The code holds the names in one theme module. A view uses a name, not a value.

| Name | Value | Use |
|---|---|---|
| `bg_canvas` | `#0C0D0F` | Text field |
| `bg_panel` | `#1A1B1E` | Popup |
| `bg_hover` | `#24262A` | Row under the pointer, row of the switch |
| `bg_control` | `#2D3035` | Button, game button, account menu |
| `bg_control_hover` | `#3A3D44` | Button under the pointer |
| `bg_control_pressed` | `#24262A` | Pressed button |
| `bg_primary` | `#ECEEF1` | Main action, toggle on |
| `bg_primary_hover` | `#FFFFFF` | Main action under the pointer |
| `bg_primary_pressed` | `#D3D6DB` | Pressed main action |
| `bg_alert` | `#3B2322` | Button that erases |
| `bg_alert_hover` | `#4C2B29` | Button that erases, under the pointer |
| `text_primary` | `#ECEEF1` | Names, titles, the steps |
| `text_secondary` | `#B6BAC2` | Message text, icons |
| `text_muted` | `#91959E` | Status, help |
| `text_on_primary` | `#1A1B1E` | Text on the main action |
| `text_alert` | `#F58478` | Dead session, problem, "Remove" |
| `border_default` | `#2D3035` | Lines in the popup |
| `border_strong` | `#4C5059` | Text field, account menu |
| `border_focus` | `#FFFFFF` | Keyboard focus |
| `border_alert` | `#F58478` | Text field with an error |

## 3. Text

The typeface is Inter. The app contains the font files, because Windows does not have Inter.

| Style | Size / line | Weight | Use |
|---|---|---|---|
| Title | 13 / 20 | Semi bold | Header, title of a message |
| Name | 13 / 20 | Medium | Account name, button |
| Body | 13 / 20 | Regular | Message text |
| Small | 12 / 16 | Regular | Status, help |

## 4. Size

| Value | Use |
|---|---|
| 320 | Width of the popup. The height comes from the content |
| 40 | Height of the header and of the footer |
| 36 | Height of an account row and of the LoL settings row |
| 32 | Height of a text field |
| 28 | Height of a button. A game button is 28 x 28, its icon is 20 x 20 |
| 16 | Space around a message. Size of an icon |
| 8 | Corner of the popup and of the account menu |
| 6 | Space between the edge of the popup and a row |
| 4 | Corner of a button, a row and a text field |

The focus ring is 1.5 wide. On a light control it has a gap of 2.

## 5. Motion

| Time | Use |
|---|---|
| 0 ms | The popup opens and closes |
| 80 ms | Colour under the pointer |
| 160 ms | Toggle, step segment |
| 900 ms | One turn of the progress ring |

If "Animation effects" is off in Windows, only the progress text changes.

## 6. Components

| Component | States |
|---|---|
| Game button (LoL, VAL) | Default, hover, pressed, focus, busy, disabled. The icon is grey at rest |
| Button | Main, secondary, alert, quiet. Each has default, hover, pressed, focus, disabled |
| Icon button | Opens the account menu, or closes the popup |
| Toggle | On, off |
| Text field | Empty, focus, filled, error |
| Account row | Default, hover, switch in progress, dimmed, dead session, rename. No row marks the active account |
| LoL settings row | Locked, unlocked, dimmed |
| Header | The app, or the account and the game of a switch, or a title. The close button is always at the right |
| Footer | Add account on the left. The Settings gear and Quit together on the right. During a task, show progress or the result. |
| Message | Question, wait, problem. The main action is at the left |
| Account menu | "Rename", "Remove" |

The account menu is 152 wide. It opens below its row. When there is no space, it opens above the row. The button "..." of a row shows under the pointer and with the keyboard focus.

The icons come from Lucide (ISC licence). Use plus, more, check, alert, pencil, trash, spinner, close and [settings](https://lucide.dev/icons/settings).

The game icons come from the files that Riot puts on the PC. No artwork of Riot is in the repo or in the app. If a file is missing, the button shows `LoL` or `VAL`.

A control comes with its issue: the LoL settings row with #14, "Sign in" for a dead session with #15, "Start with Windows" with #16. Until then, the popup does not show it.

## 7. The popup

- A click or a double click on the tray icon opens the popup and keeps it open.
- The popup opens above the tray icon, with a space of 8.
- At rest, a click in another place closes the popup.
- During a switch, a form, a change of the list or a message, a loss of the focus does not close the popup. The Windows Hello dialog takes the focus.
- The close button and a click on the tray icon always close the popup.
- Esc closes the account menu or ends a rename. Section 10 gives the rules for the distribution screens.
- A loss of the focus ends a rename, and the name does not change.
- A close during a switch does not stop the switch. The tray icon shows "busy", and its tooltip shows the step. A click on the icon opens the popup again.
- In a question or a form, a close is the same as "Cancel".
- After a good result, the popup closes after two seconds.
- The arrow keys move the focus. Enter starts the switch. In a text field, Enter saves.
- The account menu opens with the button "..." or with a right click on the row. A click in another place closes only the menu.
- The list shows a maximum of eight rows, then it scrolls. A long name is cut.

The order from top to bottom: the header, the account rows, the LoL settings row, the footer.

## 8. The text of the screens

`<account>` and `<active>` are account names. `<game>` is `League of Legends` or `VALORANT`.

### The steps of a switch

Before the first step, the footer shows `Bladesurge checks Riot Client`.

1. `Use your Windows Hello gesture`
2. `Riot Client closes`
3. `Bladesurge restores the session`
4. `Riot Client signs in`
5. The result: `<game> is ready. Press Play.`

### The steps of a change of the list

A save uses the same footer:

1. `Use your Windows Hello gesture`. The first vault can need two gestures. Show the number for each prompt.
2. `Riot Client closes`
3. `Bladesurge saves the vault`
4. `Riot Client reopens`
5. Show the save and launch results separately. An existing account keeps its name.

A rename and a remove show only `Use your Windows Hello gesture` and `Bladesurge saves the vault`, with no step segments. After that, the list shows the new state.

### Questions before the switch

A wait shows `Bladesurge waits` and the time that is left.

| Title | Text | Actions |
|---|---|---|
| A game is open | Close the game. The switch continues after that. | Cancel |
| A champion select or a match is open | Close it and switch? The active account can get a penalty. | Close and switch, Cancel |
| The active account is not saved | A switch now loses its session. Add the account first. | Add account, Close |
| The active account does not stay signed in | "Stay signed in" is off in Riot Client. The switch does not save this session. | Switch, Cancel |
| Riot Client asks for a sign-in | The switch removes the session in its file and does not save it. | Switch, Cancel |

A question or a wait can come after a close of the popup. The tray icon then shows "attention", and its tooltip tells the reason.

### Problems during the switch

| Title | Text | Actions |
|---|---|---|
| The unlock was cancelled | Nothing changed. | Try again, Close |
| Riot Client did not close | Close Riot Client in Task Manager. Then try again. | Try again, Close |
| The session is not restored | The text of the core. It tells the result of the rollback. | Try again, Close |
| A different account is signed in | Riot Client did not sign in to `<account>`. Sign in to `<account>` again. | Sign in (#15), Close |
| Riot Client does not answer | The session is restored, but the result is not known. Look at Riot Client. | Close |
| Could not open the vault | Try again. If the problem continues, review your recovery options. | Try again, Options |
| Windows Hello is not available | Set up Windows Hello in the Windows settings. Then try again. | Open settings, Close |
| Another switch or a save runs | Wait until it ends. Then try again. Nothing changed. | Try again, Close |
| The old account is not saved | Riot Client is signed in to `<account>`. The session file of the old account had no session. Its old record stays. | Close |
| The accounts cannot be read | The text of the core. No session changed. The popup shows this when it opens. | Close |
| The switch stopped | The text of the core, for each other problem. | Close, and "Try again" when it can help |

### Dead session

The wait for the sign-in shows `Bladesurge waits for the sign-in`.

| Title | Text | Actions |
|---|---|---|
| The session of `<account>` is dead | Sign in to Riot Client with "Stay signed in". Bladesurge then saves the new session. | Cancel |
| Your sign-in is complete | After Windows Hello, Bladesurge will restart Riot Client to save your session. | Cancel |
| This is not `<account>` | Riot Client is signed in to a different account. Sign in to `<account>`. | Try again, Cancel |

After a cancel, the account row shows `Dead session` and the button `Sign in`. The button starts the switch again. It does not ask the question about the sign-in if the session file names the same account.

The header is `Restore session` during the wait and `Save session` after the gesture. The tray icon shows attention while the app waits for Onar.

The other screens of a recovery (#15):

| Title | Text | Actions |
|---|---|---|
| Complete your sign-in | Approve the request in Riot Client. Bladesurge will check the account when you finish. | Cancel |
| Restarting Riot Client | Bladesurge will save your session and reopen Riot Client. | Hide |
| Saving your session | Riot Client closed. Bladesurge will reopen it after the save. | Hide |
| Riot Client reopens | Bladesurge saved your session. Riot Client opens now. This can take a moment. | Hide |
| Session saved | `<account>` has a new session. Riot Client did not reopen. You can try to open it again. | Open client, Close |
| Session saved | `<account>` has a new session. Bladesurge could not check the sign-in. Check Riot Client before you try again. | Check again, Close |
| Session not saved | The reason from the core. Then: Your saved accounts did not change. Riot Client is open again. | Try again, Close |
| The wait ended | Riot Client is open. Bladesurge did not save a new session. | Sign in, Close |
| Session saved | `<account>` has a new session. Riot Client asks for the sign-in again. Use Sign in on the account row. | Close |
| Could not find Riot Client | Check your installation. Then try again. | Try again, Close |
| Could not confirm the close | Bladesurge did not save your session. Check whether Riot Client is still open. | Try again, Close |

- The notice shows `Windows Hello starts in` with the seconds.
- If the save failed, the step `Riot Client reopens` tells `Bladesurge did not save your session.`
- A good recovery ends as a switch does: `<game> is ready. Press Play.`
- An Add account uses the same screens after the gesture. Its good end is `<account> is saved.`

### Accounts

| Screen | Text | Actions |
|---|---|---|
| No accounts | Sign in to Riot Client with "Stay signed in". Then add the account. | Add account, Settings gear, Quit |
| Add account | After Windows Hello, Bladesurge will restart Riot Client to save your session. | Save account, Cancel |
| Add account: help of the name | The name is not encrypted. Do not use a secret. | |
| Add account: name in use | Another account has this name. Use a different name. | "Save account" is off |
| Rename, in the row | The text field and the button. For a name in use, the footer shows `Another account has this name.` | Save |
| No account is signed in | Sign in to Riot Client with "Stay signed in". Then try again. | Try again, Cancel |
| The League of Legends client is open | Close it. Then try again. | Try again, Cancel |
| A game is open | Close the game. Then try again. | Try again, Cancel |
| The account does not stay signed in | Sign out of Riot Client. Then sign in with "Stay signed in", and try again. | Try again, Cancel |
| You cancelled the unlock | Riot Client is open. Bladesurge did not save this session. | Try again, Close |
| The unlock was cancelled, at a rename or a remove | Nothing changed. | Try again, Close |
| The account is not saved, The name did not change, The account is not removed | The text of the core, for each other problem | Close, and "Try again" when it can help |
| Remove `<account>`? | This erases the saved session. The Riot account does not change. Windows Hello asks for your gesture. | Remove, Cancel |

### LoL settings

`LoL settings`, with `Locked` or `Unlocked until LoL closes`.

## 9. The tray icon

- 16 x 16, with a white mark for a dark taskbar and a dark mark for a light taskbar.
- The taskbar can change its colour while the app runs. The icon follows it.
- Busy: one blade is dim.
- Attention: a red dot. A session is dead, a switch has a problem, or a switch waits for Onar.
- "Quit" is off while the session files or the vault change.
- The menu of a right click has `Open Bladesurge`, `Start with Windows` with a check mark, and `Quit`. Windows draws the menu.

## 10. Distribution screens (#31)

The [frame index](docs/figma-distribution-audit.md#7-review-of-the-distribution-screens-31-2026-12-18) gives the text and actions for each state.
The descriptions above the popups are review notes. Do not display them in the app.

### Navigation

Use the 320-pixel panel for all app screens. Place the 16-pixel gear in the existing 24 by 28 icon button.
At normal scale, the gap after Add account is 120 pixels. Leave 4 pixels between the gear and Quit.
Name the gear Settings for keyboard users and screen readers. Use the existing focus indicator.
Keep the header and actions visible. Scroll the body when the available height decreases.

Tab and Shift+Tab move between available controls in reading order. Keep the existing arrow keys in the account list.
Enter activates the focused control. Space changes a switch. Scroll the focused control into view.
Back and Esc return to the previous settings page. Restore focus to the control that opened it.
On the account list, Esc closes the popup. Close always hides the popup.
Keep questions, forms and progress visible when another window takes focus. Windows Hello can take focus without cancelling the task.

### Setup and Settings

Check Windows 11 x64, Windows Hello, Riot Client and at least one supported game. Do not unlock the vault for these checks.
Close leaves incomplete setup for the next open. Retry repeats the checks. Only the optional choices have a skip action.
Keep a missing game's button unavailable. Give the reason in its accessible description and tooltip.
Keep an existing vault and the user's choices. Do not repeat completed setup after an update.

Show the five preferences and the Updates, Diagnostics and Help actions. Only automatic updates start on.
Use the same startup setting in the tray menu and the popup. Show only controls with a working action.
Keep previous values on a failed write. Restore defaults for a damaged file and explain the change.
Preserve a newer format. Offer Updates. Do not overwrite that file.

### Capture and recovery

Show the automatic notice only on enable or a new manual sign-in, outside play and other tasks.
Show the seconds left. Save now starts Windows Hello immediately. Defer, Esc and Close stop the countdown.
If play prevents capture, do not open the popup. Offer Save session in Settings after play.
Offer the same action after cancellation or defer. Remove it when capture is off or the sign-in changes.
Do not repeat a prompt for the same sign-in. Never keep a key during a wait.

During recovery, keep the sign-in and second factor in Riot Client. Check the account before the restart notice.
Show the 10-second timer with Cancel. Cancellation keeps Sign in on the row.
Before a close, cancel leaves the client open. After the write starts, Close and Esc only hide progress.
Show the result when the user returns. Keep errors and partial results until the user responds.
Reopen at the selected game for recovery. Open the home screen for Add account and capture.

### LoL settings

Keep protection off until the user enables it. Explain that all accounts share the current settings on this PC.
Do not show a source account. Check both files before showing Locked.
Show the short notice “To keep changes after you close the game, unlock the settings first.”
During play, offer temporary unlock if protection is on. Wait until the game closes to enable or disable permanent protection.
Lock again on League exit, before normal quit and after a crash at the next start. Report a failed lock.

### Updates, reports and reset

Show the installed version, progress and last error. With automatic updates off, require Install even after a download.
Wait for an idle app. Never interrupt setup, editing, a prompt, an account operation or play.
After a failed 30-second startup check, show the restored version. Do not show success before the check passes.
Use native NSIS controls for installation and removal. Select Keep data initially. Close cancels removal.

Ask before sending reports. Explain GlitchTip, the proposed fields and IP address exposure.
Allow preview before local export. Turning reports off cancels pending sends. Keep privacy and licence information available offline.
Only show a missing key when Windows confirms it. Never offer reset for a newer vault format.
Explain the effects before the confirmation. Focus Cancel initially. Esc cancels before replacement.
During replacement, hide progress only. Keep the old vault on failure.
