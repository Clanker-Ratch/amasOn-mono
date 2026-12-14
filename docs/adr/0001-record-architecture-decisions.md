# 0001. Record architecture decisions

- **Status:** Accepted
- **Date:** 2026-12-10

## Context

We are a team of 5 and all of us work with AI. Each AI only knows what is in the repository: decisions made on Discord, in meetings or in a personal chat never reach it. If they are not written down in the repo, every AI generates code following different criteria, and within a few weeks nobody remembers why something was chosen.

## Decision

Architecture decisions are recorded as ADRs (*Architecture Decision Records*) in `docs/adr/`, using the template in `docs/adr/template.md`. An ADR is proposed and discussed in a PR, and accepted when it is merged.

An ADR is written when deciding on: the stack or a main library, the repository structure, a pattern every app must follow, the integration with external systems (such as Redsys or SMTP), or a team convention that is not obvious.

## Alternatives considered

- **Documenting in a wiki or on Discord**: the AI does not read it and it drifts away from the code. Rejected.
- **Not documenting decisions**: each person's AI follows its own criteria. Rejected.

## Consequences

- Decisions have a history, an author and a discussion, because they live in PRs.
- `AGENTS.md` requires every AI to read the ADRs before working and to stop if a task contradicts them.
- It costs a few minutes per decision. Small or easily reversible decisions do not need an ADR.
