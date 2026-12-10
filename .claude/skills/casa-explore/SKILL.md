---
name: casa-explore
description:
  Maps CASA context before touching code — the AGENTS.md router, matching Context map chapters,
  upstream ADRs and Specs in docs/index.json, and affected source files — and determines whether the
  task requires an ADR, a Spec, or neither. Use when starting a non-trivial task, investigating an
  issue, or preparing a change in a CASA Standard repository.
---

# CASA · explore

Step 4 of the delivery cycle — §9 of
[STANDARD](https://github.com/atplus-digital/casa-standard/blob/96f8d30/STANDARD.md) (pinned to the
installed toolchain snapshot). Goal: understand **why** before **what**. Do not edit any files
during this step.

0. **Pin the base.** Run `git fetch` and compare the checkout with the remote default branch. Map
   against that branch, and record its commit in the brief. If the fetch fails (offline, no remote),
   map the local checkout and say in the brief that the base is not pinned. A stale checkout reports
   shipped work as missing.
1. Read `AGENTS.md` (router): global DoD, gotchas, and the Context map.
2. Load only the `docs/context/` chapters whose "When to load" trigger matches the task. Chapters
   hold current state; dated decisions live in ADRs.
3. Traverse the causal subgraph. Filter `docs/index.json` (or the generated `README.md` files under
   `docs/adr/` and `docs/specs/`) instead of reading it whole. Pick the relevant ADRs and Specs by
   title, **and** search document bodies (`git grep`) for the names the task touches: tool, table,
   route, command, screen. Follow `builds-on` upstream and stop at accepted decisions that already
   constrain the task. For any `superseded` ADR, read its top `CURRENT TRUTH` (`VERDADE ATUAL`)
   callout and jump to `superseded-by`. Note any accepted Spec whose behavior is already in the
   code, and any ADR still `proposed` under an accepted Spec.
4. Read the code and tests touched by the task, then walk the impact checklist:
   - **callers** of what changes, including other clients of a shared package;
   - **human-facing screens** that use the same code, not only agents or APIs;
   - **data deletion and retention** paths that touch the affected records;
   - **tests that lock the current contract** and would break or need changing;
   - **infrastructure** the change depends on: extensions, services, credentials, cost.

   When running the current behavior is cheap (a test, a script, a local call), run it. Reading
   alone misses defects that a run shows.

5. Return a concise brief:
   - the base commit you mapped against;
   - active decisions constraining the task (`ADR-NNNN` + one line each);
   - the existing `SPEC-NNNN`, its status, and the case that covers the requested behavior, if any;
   - code facts with `path:line`, and a baseline for the observed problem, or "not measured" with
     the metric that would measure it;
   - the §3 decision in one line: identify the ADR to propose for a new structural decision, the
     Spec to propose or revise for an observable contract change, or why code and tests suffice
     under the current contract;
   - explicit questions for the owner: every product or business choice the task depends on that the
     repo leaves unanswered. Never invent requirements.

Revisit that decision if the scope expands, for example when a UI fix adds a new API operation.
Unmade business decisions belong in the issue tracker or, in a trackerless repo, in
`docs/BACKLOG.md` (§5.1).
