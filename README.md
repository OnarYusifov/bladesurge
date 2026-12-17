# Bladesurge

A small tray app for Windows that switches the Riot account in Riot Client. Select an account and a game. Bladesurge closes Riot Client, restores the saved session of that account and opens Riot Client at the game. It saves sessions in an encrypted vault. It does not save passwords.

- The rules: issue #1 Working agreement.
- The workflow: [`CONTRIBUTING.md`](CONTRIBUTING.md).
- The agent instructions: [`AGENTS.md`](AGENTS.md).
- The decisions: [`docs/decisions.md`](docs/decisions.md).
- The words: [`docs/glossary.md`](docs/glossary.md).

The tray popup can switch, add, rename and remove accounts. The vault uses Windows Hello.

The app is not ready for distribution yet. Recovery, automatic capture, settings protection, startup, installation and updates remain planned work.

- The complete plan: [Distribution plan](docs/distribution-plan.md).
- The design review: [Figma audit](docs/figma-distribution-audit.md).
- The next model: [Handoff](docs/next-model-handoff.md).
