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

1. **Issue.** All work starts from an issue on the SCRUM board, created with its template, after searching that it does not exist yet. It carries its estimate in minutes. No issue, no branch.
2. **Assignment.** Assign yourself the issue you are about to start. Do not assign tasks to others without talking to them first.
3. **Branch** from an up-to-date `dev`:
   ```powershell
   git switch dev
   git pull
   git switch -c feat/42-product-favorites
   ```
   Format: `type/<issue-number>-short-description`.
4. **Commits**: small, following [Conventional Commits](https://www.conventionalcommits.org/): `feat(web): add favorites page`.
5. **PR** against `dev`, never against `main`. Open it as a *Draft* if it is not ready yet. Fill in the template and include `Closes #N`.
6. **Review.** It needs 1 approval, green CI and every conversation resolved. The approval must come from a code owner (the `leads` team, see `.github/CODEOWNERS`), and GitHub requests it automatically.
7. **Merge.** Before merging, whoever merges updates `Time spent` in the PR with the total minutes worked, review fixes included; the workflow reads it at merge and copies it to the issue and the board (see [Time tracking](#time-tracking)). The author merges with *Squash and merge*. The PR title becomes the commit on `dev`, so it also follows Conventional Commits. The branch is deleted automatically and the card moves to `Done` by itself.
8. **Release to `main`.** At the end of each sprint, after the sprint review, a PR from `dev` to `main` takes the sprint's work to `main`. It follows the same review rules.

## Time tracking

We record the estimate and the real time of each task, to compare them and calibrate story points at the end of each sprint. You only write two numbers; a workflow does the rest.

- **Estimate, when you open the issue:** the minutes from [How to estimate](#how-to-estimate), as `Estimate (min): N` in the issue body, with `Story points: N` (the templates ask for both). The workflow copies them to the card and sets its `Sprint`: the current one, or the one you name with `Sprint: Sprint N` in the issue (use it for issues planned for a later sprint).
- **Actual, when you open the PR and again before merging:** the minutes actually worked on the issue, from when you pick it up, as `Time spent: X min` in the PR description, with `Closes #N`. Write your first number when you open the PR. It is a cumulative total: add the review fixes and update it right before merging, because the workflow only reads the value at merge. Breaks and waiting for review do not count. For an issue closed without a PR, write `Actual (min): X` in the issue instead.
- **The board is filled in by the workflow.** When the issue is opened it copies `Story points` and the estimate to the [board](https://github.com/orgs/Clanker-Ratch/projects/1) card and sets the current `Sprint` if it is empty, and when the PR is merged it writes `Actual (min): X` in the issue and in the `Actual (min)` field. Do not edit those fields by hand. Project automation also moves the cards (`In progress`, `In review`, `Done`) by itself.
- **Board fields:** `Story points` is the size agreed in planning. `Estimate (min)` is `Story points` x 20 x the factor of its type, recalibrated at each sprint close.
- **Reminder:** if a number is missing, the workflow adds the `time-tracking-missing` label and mentions the assignee in a comment. It never blocks a merge: fix the issue or the PR and the label goes away.
- An honest rough number is better than none. Nobody is judged by it: it is only used to plan better.

### How to estimate

Do not guess minutes. Choose the **story points** and the **type**, then compute: `Estimate (min)` = points x 20 x type factor, rounded to 5. Agents do the same.

| Points | Meaning | Closed examples |
|---|---|---|
| 1 | One small, clear change | #144 firewall ports, #145 prod environment, #146 public tracking endpoint |
| 2 | A small piece with one decision | #143 FTP server in Compose, #154 Android requirements |
| 3 | One feature with a few endpoints or screens | #33 shipment status, #147 web on the real API, #148 suppliers and items |
| 5 | A whole module, with tests and docs | #142 documents on FTP, #24 |
| 8 | Too big: split it into smaller issues | none yet |

| Type | Factor | Based on (Sprint 2) |
|---|---|---|
| Backend or feature (`feat`, Rust API) | 0.95 | 10 issues, real time was 94% of the estimate |
| Infrastructure or CI (`chore(infra)`, `ci`) | 0.3 | 4 issues, real time was 31% |
| Frontend (`area: management web`, `public web`, `driver app`) | 1.0 | only 1 issue with data (#147: 30%), not enough |
| Docs and project management (`docs`) | 1.0 | only 1 issue with data (#156), not enough |
| Anything else | 1.0 | no data |

Examples: #142 is 5 points of backend, 5 x 20 x 0.95 = 95 min (real: 92). #143 is 2 points of infrastructure, 2 x 20 x 0.3 = 12 min (real: 12). A type with fewer than 3 issues that have both values uses factor 1.0, because one issue is noise. The points and factors are recalibrated at each sprint close from the issues that have both an estimate and an actual time, so use the values of the current table.

## Working with AI

- The AI rules live in `AGENTS.md`. They are the same for the whole team, whatever the tool: `CLAUDE.md`, `GEMINI.md`, `.github/copilot-instructions.md`, `.cursor/rules/` and `.windsurf/rules/` only point to it. Never add rules to those files.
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

## Database changes

The shared database is described in [`docs/data-model.md`](docs/data-model.md), and the database wins when they disagree. To keep them equal:

- **Every schema change is a numbered SQL script in [`docs/database/`](docs/database/)** (`NNNN_short_description.sql`) and goes through a PR. Nobody alters tables in the shared database by hand without a script in the repository. The folder's [README](docs/database/README.md) explains the naming, the `dev_` prefix and who runs the scripts and when: the database team runs them by hand, never the API or a deploy.
- **The same PR updates `docs/data-model.md`** (tables, columns, keys, indexes, checks, views and triggers). The PR template has a checkbox for it.
- A non-blocking CI job comments, and labels `needs-data-model`, on a PR that changes `docs/database/*.sql` and does not touch `docs/data-model.md`. It never stops a merge: the reviewer decides.
- If you find that the database differs from the document, open an issue or fix the document with the real definitions (`SHOW CREATE TABLE`). Do not guess columns.

## Communication

- **Discord**: day-to-day coordination. GitHub activity (PRs, reviews, issues) is posted there automatically.
- **GitHub**: tasks (issues and board), code (PRs) and decisions (ADRs).
