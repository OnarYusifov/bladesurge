# Bladesurge: glossary

Use one word for one meaning. Use these words in the docs, the issues, the code and the UI text.

| Word | Meaning |
|---|---|
| account | One Riot account of a user. The app shows a name that the user gives or that auto capture generates. |
| active account | The account that is signed in to Riot Client now. |
| session | The data that Riot Client keeps to stay signed in to an account without the password. |
| session file | The file in which Riot Client keeps the session: `RiotGamesPrivateSettings.yaml`. |
| save | To copy the session of the active account from the session file into the vault. |
| restore | To write the session of an account from the vault into the session file. |
| switch | The full operation: close Riot Client, restore the session of the selected account, start the selected game. |
| dead session | A session that Riot Client does not accept. Riot ends a session after a password change, and possibly after a time. |
| vault | The encrypted file in which Bladesurge keeps the saved sessions. |
| vault key | The symmetric key that encrypts the vault. It is never on the disk in plain text. |
| unlock | The step in which Onar proves the identity, so that the app can get the vault key for one switch. |
| Windows Hello | The Windows function that proves the identity with a fingerprint, a face or the Windows PIN. A key in the TPM is its base. |
| TPM | The security chip of the PC. It holds keys that no program can copy. |
| DPAPI | The Windows function that encrypts data for one Windows user on one PC. |
| Riot Client | The program of Riot that signs in and starts the games. |
| game | League of Legends (LoL) or VALORANT (VAL). |
| tray icon | The icon of Bladesurge in the notification area of the taskbar. |
| tray popup | The small window that opens from the tray icon. It shows the accounts. |
| account row | One line in the tray popup: the account name, a LoL button and a VAL button. |
| settings lock | The read-only state of the LoL settings files, so that each account uses the same settings. |
| LoL settings files | `PersistedSettings.json` and `game.cfg` in the Config folder of League of Legends. |
| Vanguard | The anti-cheat of Riot. It runs with the games. |
| eyebrow text | A small label above a heading. The design of Bladesurge does not use it. |
