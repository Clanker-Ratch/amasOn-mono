# Contributing

Everything in this repository is written in English: code, comments, docs, issues, pull requests and commit messages.

## Set up your machine (once)

```powershell
git config --global user.name "First Last"
git config --global user.email "the-email-of-your-github-account"
```

- The email must be the one on your GitHub account, or your commits will not be linked to your user.
- Authenticate with `gh auth login` or an SSH key.
- Enable two-factor authentication (2FA) on GitHub: the organization requires it.
- Line endings are handled by `.gitattributes` (LF in the repo). You do not need to touch `core.autocrlf`.

## Workflow

1. **Issue.** All work starts from an issue on the SCRUM board, created with its template. No issue, no branch.
2. **Assignment.** Assign yourself the issue you are about to start and move it to `In progress`. Do not assign tasks to others without talking to them first.
3. **Branch** from an up-to-date `dev`:
   ```powershell
   git switch dev
   git pull
   git switch -c feat/42-product-favorites
   ```
   Format: `type/<issue-number>-short-description`.
4. **Commits**: small, following [Conventional Commits](https://www.conventionalcommits.org/): `feat(web): add favorites page`.
5. **PR** against `dev`, never against `main`. Open it as a *Draft* if it is not ready yet. Fill in the template, include `Closes #N`, and move the card to `In review` when you request a review.
6. **Review.** It needs 1 approval, green CI and every conversation resolved. The approval must come from a code owner (the `leads` team, see `.github/CODEOWNERS`), and GitHub requests it automatically.
7. **Merge.** The author merges with *Squash and merge*. The PR title becomes the commit on `dev`, so it also follows Conventional Commits. The branch is deleted automatically and the card moves to `Done`.
8. **Release to `main`.** At the end of each sprint, after the sprint review, a PR from `dev` to `main` takes the sprint's work to `main`. It follows the same review rules.

## Working with AI

- The AI rules live in `AGENTS.md` (Claude Code loads them through `CLAUDE.md`). They are the same for the whole team.
- **You are responsible for all the code in your PR**, whether you wrote it or not. If you cannot explain a line, do not push it.
- If you notice the AI repeatedly doing something wrong, the fix is a PR that improves `AGENTS.md`, not a tweak in your personal settings.
- Share prompts and tricks that work with the team on Discord.

## Code review

**As the author:**

- Review your own diff before requesting a review.
- Keep PRs small: under about 400 lines. If it is bigger, split it.
- Reply to every comment or mark it as resolved.

**As the reviewer:**

- Review within 24 hours.
- In *Files changed*, comment with **Start a review**, not with single comments, and finish with *Comment*, *Approve* or *Request changes*.
- Mark the weight of each comment: `nit:` (detail, not blocking), `question:` or `blocker:` (must change).
- Comment on the code, not on the person.
- What to look for: it does what the issue asks and nothing more; it is readable; edge cases; security; tests.
- For AI-generated code, also check for: invented or outdated functions and libraries, duplicated code that already existed, extra code, and compliance with `AGENTS.md` and the ADRs.
- AI can help you review, but **the approval is yours**: you are as responsible for that code as the author.

## Architecture decisions

Important decisions are documented as ADRs in `docs/adr/`. To propose one, open a PR with the ADR in *Proposed* status and discuss it in the PR itself. If something is agreed on Discord, someone turns it into an ADR or an issue: if it is not in the repo, it has not been decided.

## Communication

- **Discord**: day-to-day coordination. GitHub activity (PRs, reviews, issues) is posted there automatically.
- **GitHub**: tasks (issues and board), code (PRs) and decisions (ADRs).
