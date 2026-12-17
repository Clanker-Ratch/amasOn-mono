# amasOn

@AGENTS.md

## Claude Code specifics

- For changes that touch several files or apps, start in **plan mode** and wait for approval before editing.
- Personal preferences go in `CLAUDE.local.md` or in your `~/.claude/CLAUDE.md`, never in this file. This file belongs to the team and changes through a PR.
- Shared settings live in `.claude/settings.json` (they also turn off the AI attribution that `AGENTS.md` forbids). Personal ones go in `.claude/settings.local.json` (ignored by git).
