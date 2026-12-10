---
name: casa-review
description:
  Reviews a proposed CASA ADR or Spec before human acceptance in a fresh context — checks facts,
  feasibility, collateral impact and document readiness against the code at the current default
  branch, reports findings with evidence and severity, and gives a verdict. Use after casa-propose
  and before asking the owner to accept, or when asked to review a proposal.
---

# CASA · review

Before acceptance, in steps 2–3 of the delivery cycle — §9 of
[STANDARD](https://github.com/atplus-digital/casa-standard/blob/96f8d30/STANDARD.md) (pinned to the
installed toolchain snapshot). **This step is assistive, never a gate:** it prepares the human
decision on the PR and never approves anything. Do not edit the proposal; report what the author
should change.

1. **Independence.** The author of a proposal does not review it. Run in a fresh context (a subagent
   or a new session) that has only the document paths and the base, never the authoring conversation
   or the expected conclusion. For a package of an ADR and several Specs, you may split the lenses
   across reviewers. If no fresh context is available, run the lenses in sequence and say in the
   report that the review was not independent.
2. **Pin the base.** Run `git fetch` and review against the remote default branch. If the fetch
   fails (offline, no remote), review the local checkout and say in the report that the base is not
   pinned. Record its commit, the document's merge-base, and how far the base moved since then.
   Reread any cited file that changed in the meantime. The verdict holds only for this revision of
   the documents and the base.
3. **Lens 1 — facts.** Check every claim about how the system is today (a file that does something,
   a number, a limit, a behavior) at `path:line` on the base. Start with the claims that support the
   problem and the decision. Run the behavior when that is cheap.
4. **Lens 2 — feasibility.** For each proposed change: do the pieces it depends on exist? What has
   to be built from scratch? Does a platform, security or infrastructure constraint block it? Is the
   size realistic for the files and tests it touches?
5. **Lens 3 — collateral impact.** Find who uses what changes (`git grep` the callers, shared
   packages, human-facing screens), tests that will break, open PRs on the same files, decisions in
   progress on the same subject, public contracts and data formats, and data deletion paths.
6. **Lens 4 — readiness.** Run `python3 scripts/docs-check`. Then check what it cannot: one decision
   per ADR with real options, including the smallest change; a `## Confirmation` that verifies the
   decision; an explicit plan to supersede accepted ADRs; every numbered edge case exercised by a
   DoD line or a test, and tests still to be written stated as such; `## Open questions` empty
   before acceptance; deferred work under `## Out of scope`. Look for **owner decisions hidden in
   the technical text** and list them as questions.
7. **Findings.** One row per finding: id (by lens: F1, V1, I1, R1…), the claim, where it is, the
   result (holds · differs · partial · unverifiable), the evidence (`path:line @commit`, or a
   command and its output), the severity, and the action for the author. A **blocker** prevents
   accepting this revision: a wrong central fact, a conflict with an accepted or in-progress
   decision, a missing dependency, a DoD or Confirmation command that cannot run even after
   implementation, an open question, or a red `docs-check`. A **concern** can be fixed without
   changing the decision. A **note** needs no change.
8. **Verdict.** Not ready (at least one blocker) · ready with concerns · ready for the human
   decision. Never write "approved": the owner accepts on the PR. List "what to fix before
   acceptance", one line per blocker or concern.
9. **Optional plain-language summary.** If the approver is not technical, add a short section: the
   decision in one sentence, the problem it solves, before → after, impact, cost and risks,
   alternatives, and the owner decisions. Label every number as measured, from the code, or
   estimated (by whom), and use no file paths, function names or unexplained acronyms outside the
   findings table.

Report the verdict, the counts by severity, the base commit, and whether the review was independent
at the top.
