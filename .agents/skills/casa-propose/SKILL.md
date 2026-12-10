---
name: casa-propose
description:
  Turns a requirement into a review-ready CASA ADR or Spec — evaluates STANDARD §3 triggers,
  reserves the next number via scripts/docs-reserve, writes EARS edge cases, and defines an
  executable DoD with real repository commands. Use when a task introduces a structural decision or
  new/changed observable behavior.
---

# CASA · propose

Steps 1–3 of the delivery cycle — §9 of
[STANDARD](https://github.com/atplus-digital/casa-standard/blob/96f8d30/STANDARD.md) (pinned to the
installed toolchain snapshot). Context not mapped yet? Run `casa-explore` first.

1. **Trigger (§3):** structural decision → ADR. Observable contract (API, user flow, meaningful edge
   cases) → Spec. A new edge case belongs in the Spec. Add an ADR when the change also introduces a
   structural choice, such as who owns retry state across services. Neither trigger → write no
   document.
2. **Reserve and scaffold from template:** `python3 scripts/docs-reserve adr "title"` or
   `python3 scripts/docs-reserve spec "title"`. Use the reserved number and edit the file at the
   path printed by the command.
3. **ADR** (`status: proposed`): context, decision drivers, options with pros and cons, one-sentence
   decision, consequences, and `## Confirmation` with a practical command verifying compliance
   (§5.1). Current state never goes into an ADR — put it in a context chapter. When superseding an
   accepted ADR, in the commit that accepts the new ADR mark the old one `superseded`, set
   `superseded-by`, and add the top `CURRENT TRUTH` callout (max 3 lines). State the observed
   problem (incident, bug, request) in the context, and always list the smallest change that solves
   it among the options, even when it is not the one chosen.
4. **Spec** (`status: draft`): cite foundational ADRs in `builds-on`; define Flow, Contract, and
   numbered Edge cases, preferably in EARS ("WHEN trigger, THE SYSTEM SHALL response"). Anything
   undecided goes under `## Open questions` as `- [ ]` — blocking implementation on that point.
   Deferred or excluded work goes under `## Out of scope`, naming where it is tracked.
5. **DoD (§7):** REAL repository commands with a binary pass criterion in comments; every numbered
   edge case must be exercised by a DoD line or a test it runs (`# cases 1–4`). A DoD containing
   only generic router commands lacks spec-level closure.
6. **Owner decisions:** reread the draft and list every product or business choice it depends on,
   such as a default, what is left out, a cost accepted, or what wins a tie. Each one becomes a
   question for the owner under `## Open questions` (or in `docs/BACKLOG.md` for an ADR in a
   trackerless repo), with your recommendation. Never settle it inside the technical text (§5.1).
7. Run `python3 scripts/docs-check --emit-index` and `python3 scripts/docs-check` until green.
8. **Independent review:** before asking for acceptance of an ADR, of several documents together, or
   of a Spec that changes a public contract, have `casa-review` run on the documents in a fresh
   context (a subagent or a new session) without this conversation. For a single small Spec, a
   `casa-review` pass in this session is enough if its report says it was not independent. Fix the
   blockers it reports, and attach its report to the PR. Then present the proposed text or diff for
   human review. When promoting it to `accepted`, point in the PR to the human decision covering
   that revision. Reuse an explicit acceptance of the same text. A request to ship a feature sets
   its scope. A contract written afterward still needs review. Stop here: promoting
   `proposed → accepted` or `draft → accepted` is a human decision on the PR.

Evidence: every claim about existing code cites a path you opened. Before writing that a change
reuses an existing mechanism, trace the call path from the new caller to it.

Delivery too large for a single atomic close? Split into separate specs or move deferred scope to
`## Out of scope` (casa-standard:ADR-0012).
