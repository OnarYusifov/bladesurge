# Bladesurge: the Riot session

This doc is the result of the research issue #3 (2026-12-06). It tells how Riot Client keeps a session, and how Bladesurge saves and restores it.

The distribution interview adds immediate recovery saving and optional automatic capture. These features are not implemented yet.
See [the distribution plan](distribution-plan.md), sections 7 and 8, and issues #15 and #33.
Those operations require Windows Hello before the close and reopen Riot Client after the save.

Each fact has a mark:

- **[PC]** The fact was examined on the PC of Onar. Only key names, file names and versions were read. No value of the session file was read.
- **[S1]** to **[S7]** The fact comes from a source in section 15. An agent read the source on 2026-12-06.
- **[T1]** Onar proved the fact with the test T1 on 2026-12-06. The result is in section 13.
- **Not proven** The fact needs a test of Onar with a real account. The tests are in section 13.

Riot does not document any of this. Riot Client version on the PC: 143.0.18.5374 [PC].

## 1. Summary

1. The session of the active account is in one file: `RiotGamesPrivateSettings.yaml`. A copy of this file, restored later, signs the account in without the password [S1] [S2] [S3] [T1].
2. Riot Client writes a session to the file only when "Stay signed in" is selected [S1] [S2].
3. Riot Client changes its tokens while it runs. It writes the newest tokens to the file when it closes. An old copy can be dead [S1]. Thus Bladesurge must save the session of the outgoing account at each switch, after a clean close.
4. Riot Client has a local API on the loopback address. Bladesurge uses it to close the client cleanly, to read which account is signed in, and to see if a restore worked (decided on 2026-12-06).
5. Two open-source tools use the same method. One of them also uses Windows Hello [S1] [S2].
6. Onar proved the save and the restore of one account by hand (test T1, 2026-12-06). The switch between two accounts is not proven. The first switch with the app is that test (#10).

## 2. The files

| Path | Content | Bladesurge |
|---|---|---|
| `%LOCALAPPDATA%\Riot Games\Riot Client\Data\RiotGamesPrivateSettings.yaml` | The session file of Riot Client [S1] [S2] [S3] | Save and restore |
| `%LOCALAPPDATA%\Riot Games\Riot Client\Data\Sessions\` | More session data, if the folder exists [S1]. It does not exist on the PC [PC] | Save and restore, if it exists |
| `%LOCALAPPDATA%\Riot Games\League of Legends\Data\RiotGamesPrivateSettings.yaml` | The session file of the LoL client [S1]. It exists on the PC. On 2026-12-06 it had 32 bytes and only the key `riot-login.persist`, so it held no session [PC] | Save and restore |
| `%LOCALAPPDATA%\Riot Games\Riot Client\Config\lockfile` | The port and the password of the local API. It exists only while Riot Client runs [S1] [S2] [PC] | Read only. Never save |
| `%LOCALAPPDATA%\Riot Games\Riot Client\Config\RiotClientSettings.yaml` | Settings: the region, the locale, the last games [PC]. No session | Do not change |
| `%PROGRAMDATA%\Riot Games\RiotClientInstalls.json` | The path of `RiotClientServices.exe` and of each game [PC] | Read only |

The two tools differ. One tool saves the full `Data` folder, so that it continues to work if Riot divides the session into more files [S2]. The other tool saves a list of files and folders [S1]. Bladesurge saves the full `Data` folder of Riot Client and the session file of the LoL client. This is a default. The plan of #9 can change it.

On 2026-12-06 the `Data` folder of Riot Client held only `RiotGamesPrivateSettings.yaml` [PC].

## 3. The keys of the session file

Bladesurge does not need to understand the full file. It copies the file as a whole. It reads only a small number of keys, to know if the file holds a session.

| Key | Meaning | Source |
|---|---|---|
| `rso-authenticator` with `tdid` | The device cookie. It names this PC, not an account. Without it, Riot asks for an email code or the second factor again | [S1] [S2] [PC] |
| `psl.authorization.riot-client.refresh_token` | The token that keeps the sign-in. A value that is not empty means that the file holds a session | [S1] [PC] |
| `psl.authorization.riot-client.last_token_creation_time` | The time of the last token, in milliseconds | [S1] [PC] |
| `psl.authorization.riot-client.max_duration_between_restores` | The maximum time between two restores, in seconds. One source gives about 453 days | [S1] [PC] |
| `psl.authorization.riot-client.is_dpop_bound` | A flag. It can mean that the token is bound to a key of the client. See the paragraph below | [PC] |
| A cookie entry with `name: ssid` | The older form of the session | [S1] |

**With no session.** On 2026-12-06 the file on the PC held `psl.authorization.riot-client` with a short value, and `rso-authenticator.tdid`. It held no refresh token and no `ssid` entry, while Riot Client ran. The file had 505 bytes [PC]. The probable cause: the sign-in was made without "Stay signed in". The result of T1 agrees with this.

**With a session.** After a sign-in with "Stay signed in" and a clean exit, the file had about 3,650 bytes. Below `psl.authorization.riot-client` it held these keys: `claims`, `id_token`, `is_dpop_bound`, `last_token_creation_time`, `max_duration_between_restores`, `original_token_creation_time`, `refresh_token`, `refresh_token_write_count`, `refresh_tokens_session_id` and `scopes`. The refresh token is on one line, in double quotes. The file held no `ssid` entry [PC].

Not proven: the meaning of `is_dpop_bound`. If the token is bound to a key that is not in the saved files, a restore after a sign-in of a different account can fail. The test T1 passed, so a restore of the same account on the same PC works. The switches of #10 also worked: account A was signed in with no password after account B signed in, two times.

A rule for the code: a function that examines the session file gives only a yes or a no, and the two time values. It never gives a token to a log or to an error text.

The claim `sub` of the `id_token` is the PUUID of the account. A save compares it with the active account (section 4). The comparison gives only: the same account, a different account, or not known. It assumes that Riot Client always writes the `id_token` and the `refresh_token` together, as in the keys above. This is not proven.

## 4. "Stay signed in"

- Without "Stay signed in", the tokens stay in memory only. They do not survive a restart of Riot Client [S1].
- The local API tells the state: `GET /rso-auth/v1/session` gives `persistLogin` [S1] [S2].
- A sign-in with Google can give `persistLogin: false` although the file holds a `psl` refresh token. One tool then trusts the file [S1].
- On 2026-12-16 this occurred on the PC. Onar selected "Stay signed in", and the file held a refresh token, but the save read `persistLogin: false` [PC].
- If `persistLogin` is false, the session file decides. It must hold a session, and the claim `sub` of its `id_token` must be the PUUID of the active account.
- The comparison is necessary. The file can hold an old session of a different account.
- Bladesurge tells Onar to select "Stay signed in" when it finds a sign-in that is not kept.

## 5. The device cookie

The `rso-authenticator` section is for the PC, not for an account. Riot keeps it when the player signs out [S2]. A save of the full file contains it, and a restore writes it back. All accounts are on one PC, so each saved copy holds a device cookie of this PC.

To remove a session from the file and keep the device cookie, a tool keeps only the `rso-authenticator` section and removes all other content [S1] [S2]. Bladesurge uses this form when it must start Riot Client at the sign-in (#13, #15).

Not proven: that a restore of an older device cookie causes no new code request.

## 6. The token change

This is the most important fact for the design.

- Riot Client changes its tokens while it runs. It keeps the newest tokens in memory [S1].
- When Riot Client closes cleanly, it writes the newest tokens to the session file [S1].
- A client that still runs writes its tokens over a restored file when it closes. Thus a restore is only correct when no Riot process runs [S1].
- A copy that was made before the token change can be dead [S1]. Not proven on the PC: test T3.

The results for Bladesurge:

1. Close Riot Client cleanly before a save.
2. Save the session of the outgoing account at **each** switch. The copy in the vault from the last switch is old.
3. Make sure that no Riot process runs before a restore.
4. If the PC or Riot Client stops in an abnormal way, the saved session of the active account can be dead. Then Onar signs in by hand (#15).

## 7. The local API

Riot Client and the LoL client each have an HTTP server on `127.0.0.1` with a certificate that they sign themselves [S2].

**Access** [S1] [S2] [PC]:

- The lockfile has one line with five fields: `name:pid:port:password:protocol`. On the PC the name is `Riot Client` and the protocol is `https`.
- A request uses basic authentication with the user `riot` and the password of the lockfile.
- A lockfile can stay after a crash. Make sure that the process with the `pid` runs and has the correct name [S2].
- The password of the lockfile is a secret. Do not write it to a log.

**Calls to Riot Client:**

| Call | Use | Source |
|---|---|---|
| `GET /rso-auth/v1/session` | `type` (`authenticated`, `needs_credentials`, `needs_multifactor_verification`) and `persistLogin` | [S1] [S2] |
| `GET /rso-auth/v1/authorization` | `subject`: the identifier of the account (PUUID) | [S2] [S3] |
| `GET /riot-client-auth/v1/userinfo` | `sub` (PUUID), the game name and the tag line | [S1] [S2] |
| `GET /player-account/aliases/v1/active` | The game name and the tag line | [S1] |
| `POST /process-control/v1/process/quit` | A clean close. The client writes its tokens to the file first | [S1] |

**Call to the LoL client** (its own lockfile is in the install folder of the game):

| Call | Use | Source |
|---|---|---|
| `GET /lol-gameflow/v1/gameflow-phase` | The phase of the LoL client | [S1] [S2] |

The answers of some calls contain tokens. Bladesurge reads only the fields in the tables. It sends no credentials to the API. Nothing in the API accepts credentials [S3].

## 8. The processes

**Client processes** that Bladesurge closes [S1] [S2]. On the PC, `Riot Client`, `RiotClientServices` and `RiotClientCrashHandler` ran on 2026-12-06 [PC].

- `RiotClientServices.exe`
- `Riot Client.exe`
- `RiotClientUx.exe`
- `RiotClientUxRender.exe`
- `LeagueClient.exe`
- `LeagueClientUx.exe`
- `LeagueClientUxRender.exe`
- `RiotClientCrashHandler.exe`
- `LeagueCrashHandler64.exe`

**Game processes**, which mean that a match can be in progress [S1] [S2]:

- `League of Legends.exe`
- `VALORANT-Win64-Shipping.exe`

**Vanguard** (`vgc`, `vgtray`): Bladesurge never stops it and never changes it.

**The clean close** [S1]:

1. Send `POST /process-control/v1/process/quit`.
2. Wait a maximum of 8 seconds for the client processes to stop.
3. If a process still runs, stop it by force. Do a maximum of 4 rounds.
4. If a client process still runs after that, stop the switch and tell Onar. Do not restore.

**The question before a close** (decided in #6 and on 2026-12-06):

- Ask when a game process runs.
- Ask when the phase of the LoL client is `ReadyCheck`, `ChampSelect`, `GameStart`, `InProgress`, `Reconnect` or `CheckedIntoTournament` [S1] [S2]. A close in these phases costs a dodge or a leave.
- Do not ask when the LoL client is in the lobby.

Both tools refuse the switch in these cases [S1] [S2]. Bladesurge asks, as Onar decided.

All process names, phase names and times are data (rule 10 of #1).

## 9. The start of a game

- The path of Riot Client: read `rc_live`, then `rc_default`, in `%PROGRAMDATA%\Riot Games\RiotClientInstalls.json`. Use the first path that exists [S1] [S2]. On the PC both keys give `C:/Riot Games/Riot Client/RiotClientServices.exe` [PC].
- League of Legends: `RiotClientServices.exe --launch-product=league_of_legends --launch-patchline=live` [S2] [S4].
- VALORANT: `RiotClientServices.exe --launch-product=valorant --launch-patchline=live`. Proven on 2026-12-16: Riot Client opened the page of VALORANT. The settings file on the PC has the keys `league_of_legends.live` and `valorant.live`, which agrees with these names [PC] [S7].
- Set the working folder to the folder of the program [S2].
- The shortcuts of Riot on the PC use the same arguments for the two games [PC].
- **Riot Client does not start the game by itself.** It opens the page of the game, and the player presses Play. Riot tells this for 2026 in its [FAQ](https://support.riotgames.com/en-us/riot/client/riot-client-faq). On 2026-12-16 the log of Riot Client 144 showed the flag `autoLaunch.disabled` with the value `true` [PC].
- Bladesurge does not go around this step (#10).

## 10. The life of a session

- A sign-out with the button of Riot Client can end the session on the server. Then the saved copy is dead. Bladesurge never uses the sign-out. It closes the client [S2]. Not proven.
- A password change ends all sessions. Not proven, but probable.
- Riot Client 137 and later writes the two time values of section 3. After `last_token_creation_time` plus `max_duration_between_restores`, a restore fails. One tool refuses the restore after this time plus 24 hours [S1].
- The long life of a session is not examined by any source [S2].

**How Bladesurge finds a dead session:**

1. Before the restore, with no network: the time values of section 3.
2. After the start of Riot Client: `GET /rso-auth/v1/session`. The type `authenticated` means that the restore worked. The type `needs_credentials` or `needs_multifactor_verification` means that Onar must sign in. One tool waits a maximum of 45 seconds for the answer [S1].

## 11. Which account is active

- While Riot Client runs: `GET /riot-client-auth/v1/userinfo` gives the PUUID, the game name and the tag line.
- Bladesurge keeps the PUUID with each saved account. After a restore it compares the PUUID of the API with the PUUID of the selected account. If they are different, it tells Onar.
- The PUUID is personal data. It stays in the encrypted part of the vault. It does not go to a log, the repo or an issue.
- The index of the vault holds, in plain text, only the name that Onar gives to the account (the decision of #8). Bladesurge does not read the Riot ID from the API.
- While Riot Client does not run: the claim `sub` of the `id_token` in the session file gives the PUUID. If the file holds a session but names no account, the switch stops.

## 12. The sequences

**Save** (the active account goes into the vault):

1. Make sure that the vault is readable, that no game and no LoL client runs, and that Riot Client is signed in. Make sure that the program of Riot Client exists for the restart.
2. Read the identity of the active account from the local API. Make sure that the sign-in is kept (section 4).
3. Ask for the unlock. A cancel leaves Riot Client open and changes nothing. The first save makes the vault and can need two gestures.
4. Examine the vault file, the record, the processes and the identity again. If one changed during the gesture, stop.
5. Close Riot Client cleanly and wait (section 8).
6. Make sure that the session file holds a session (section 3) and names the account. If the `id_token` names a different account, stop.
7. Encrypt the files into the vault record of the account. A record with the same PUUID is replaced. Erase the key and the session data.
8. Start Riot Client again and examine the result (section 10). After an Add account, it opens at the home screen.

The unlock comes before the close since #15. Thus a cancelled gesture closes nothing. The key stays in memory only from the gesture to the end of the write.

After a confirmed close, each failure keeps the old vault, erases the temporary data and starts Riot Client again. The app reports the result of the save and the result of the restart separately. If the close is not confirmed, the app does not start a second client.

The save has no question and no forced stop: with a game or the LoL client open, it stops. The switch has the question of section 8 and the forced stop.

**Recovery** (the saved session of the selected account is dead, #15):

1. The switch ends with a dead session (section 10). The key and the session data are erased. Only the identifier of the record and the PUUID stay in memory.
2. Riot Client stays at the sign-in. Onar signs in by hand with "Stay signed in". The app only reads the state. A prompt for a second factor continues the wait. The wait has a maximum of 10 minutes.
3. A different account stops the recovery. Nothing changes.
4. The app shows a notice for 10 seconds. A cancel leaves Riot Client open and saves nothing.
5. The save sequence above runs. It replaces only the record of the selected account.
6. The session file must be new. If its bytes are the same as the dead record, the app does not save it. This occurs when Onar signs in without "Stay signed in". If Riot Client tells that it does not keep the sign-in, the app examines this before the close, and nothing closes.
7. Riot Client starts again at the selected game. Onar presses Play.

**Restore** (an account comes out of the vault):

1. Make sure that no client process runs.
2. Decrypt the record. Examine the full record before a change of a live file, so that a damaged record does not destroy the live session [S2].
3. Keep the live files for a rollback [S1].
4. Remove the live files of section 2. Write the files of the record.
5. Erase the decrypted data from memory.

**Switch** (the order of #10, one unlock):

1. Find the selected account in the index of the vault. This needs no unlock. Make sure that the program of Riot Client exists.
2. Wait until no game runs. Ask the question of section 8. Read the identity of the active account (section 11).
3. Ask for the unlock. Examine the record of the selected account. Make sure that the active account is in the vault. If not, stop. Nothing is closed at this time.
4. Examine the identity, the processes and the phase again. If one changed, stop. Then close the clients (section 8).
5. Read the live files. If they hold a session of the active account, replace its record. Write the vault. If they hold a different session, stop. After a forced stop, the file must name its account.
6. Restore the selected account. If a write fails, do the rollback and tell Onar.
7. Erase the key and the session data. Start Riot Client for the game (section 9).
8. Examine the result (section 10).

**Riot Client shows the sign-in, and the session file holds a session.** Riot Client can show the sign-in for a short time while it restores a session. The app waits until the state is stable for 5 seconds. If the sign-in stays, the app asks Onar. After a "yes", it removes that session and does not save it. A "no" changes nothing.

The vault write comes before the first change of a live file. Thus the session of the active account is always in the vault or in the session file. A session that Onar agreed to remove is the only exception.

A file of a process that just stopped can stay locked for a moment. Try a file operation a small number of times before an error [S2].

## 13. The tests for Onar

An agent does not do these tests. Onar does them and writes only the result in the issue: pass or fail, and what Riot Client showed. Do not write a Riot ID or a value of a file in the issue.

**The results (2026-12-06).** T1 passed. Onar did not do T2 and T3 by hand. The first switch between two real accounts with the app is the test for these points. It is the acceptance test of #10.

Put the copies of the tests in a folder outside the repo. They are sessions in plain text. Delete them after the tests.

**T0. The cause of the empty file.** Riot Client runs and an account is signed in. Was "Stay signed in" selected at the last sign-in? Expected: no.

**T1. A save and a restore of one account.**

1. Sign in to account A in Riot Client with "Stay signed in".
2. Close Riot Client with "Exit" in its tray menu. Make sure in the Task Manager that no Riot Client process runs.
3. Move `%LOCALAPPDATA%\Riot Games\Riot Client\Data\RiotGamesPrivateSettings.yaml` to the test folder with the name `A.yaml`.
4. Start Riot Client. Expected: the sign-in screen. Close Riot Client with "Exit".
5. Copy `A.yaml` back to the `Data` folder with the name `RiotGamesPrivateSettings.yaml`.
6. Start Riot Client. Expected: account A is signed in, with no password.

Result of T1 (Onar, 2026-12-06): pass. With the file moved out, Riot Client showed the sign-in screen. With the copy put back, the account was signed in with no password.

**T2. A switch between two accounts.** Not done by hand. Onar did it with the command of #10 on 2026-12-16: pass, with three switches (A, then B, then A). It examined these points: a saved copy of account A is still good after account B signed in, the copy of the LoL client, and the launch arguments for VALORANT.

1. After T1, close Riot Client with "Exit". Move the session file to the test folder as `A.yaml` again. This is the new copy of A.
2. Start Riot Client. Sign in to account B with "Stay signed in". Riot can ask for a code. Close Riot Client with "Exit".
3. Move the session file to the test folder as `B.yaml`.
4. Copy `A.yaml` to the `Data` folder as `RiotGamesPrivateSettings.yaml`. Start Riot Client with the League of Legends shortcut. Expected: account A is signed in and League of Legends starts.
5. Close all. Move the session file to the test folder as `A.yaml` again. Copy `B.yaml` in. Start with the command for VALORANT of section 9. Expected: account B is signed in and VALORANT starts.

**T3. An old copy** (optional, it tells how strict the token change is).

1. Keep the first `A.yaml` of T1 as `A-old.yaml` before step T2.1.
2. After T2, restore `A-old.yaml`. Expected: not known. If Riot Client shows the sign-in, old copies are dead, and section 6 is proven.

**T4. The local API** (optional). Onar approves, and an agent runs one read of `GET /rso-auth/v1/session` that prints only `type` and `persistLogin`.

## 14. The terms of Riot and the risks

**The terms** [S5] [S6]:

- The Terms of Service forbid "unauthorized third party programs" that "interact with the Riot Services in any way". The text does not name Riot Client, local files, sessions or account switchers.
- The Terms forbid that another person uses an account. They do not forbid that one person has more than one account in the text that was read.
- The page "Third Party Applications" says that Riot only takes issue with applications that impede the competitive nature of the games or violate the terms. It gives no list of safe applications.
- Thus Bladesurge has no approval of Riot. It gives no advantage in a game, does not touch a game or Vanguard, and sends no credentials. Public tools use the same method. A risk for the account stays, and Onar accepts it or not.

**The risks:**

| Risk | Effect | Answer |
|---|---|---|
| Riot changes the session file or the local API in an update | A switch fails | The knowledge of the format is in one module. A failed restore does a rollback. Onar signs in by hand |
| The token change makes a saved copy old | A dead session | Save at each switch, after a clean close (section 6) |
| Riot Client stops in an abnormal way | The copy of the active account can be dead | The dead session flow (#15) |
| The session of the active account is in the session file in plain text | A program of the same Windows user can read it | Onar decided on 2026-12-06: the session goes back to the vault only at a switch |
| A wrong close during a match or a champion select | A penalty | The question of section 8 |
| Riot asks for a code after a restore | One more step for Onar | Keep the device cookie (section 5) |

## 15. Sources

- **[S1]** accshift, the Riot code in `crates/accshift-core/src/platforms/riot/`: https://github.com/klNuno/accshift
- **[S2]** riot-account-switcher, the README and the files `RiotClient.cs`, `SessionStore.cs`, `Vault.cs`, `HelloKey.cs`: https://github.com/R-luiz/riot-account-switcher
- **[S3]** league-account-manager, the README: https://github.com/MarceloVarela/league-account-manager
- **[S4]** RiotKiller, the README and `RiotKiller.cpp`: https://github.com/Arecsu/RiotKiller
- **[S5]** Riot Games Terms of Service, last modified on 2024-12-01, sections 1 to 12: https://www.riotgames.com/en/terms-of-service
- **[S6]** Riot Games support, "Third Party Applications": https://support.riotgames.com/en-us/riot/events/third-party-applications
- **[S7]** A search result for the launch arguments of VALORANT. The page was not read in full. The fact is marked "not proven".

Not found: the Riot entry of the TcNo Account Switcher (`Platforms.json` gave an error 404 at three addresses).
