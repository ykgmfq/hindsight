---
name: speckit-wrapup-finish
description: 'Close out a finished Spec Kit feature: living spec, ADRs, remove plan/tasks/research and other delivery artifacts'
compatibility: Requires spec-kit project structure with .specify/ directory
metadata:
  author: local
  source: wrapup:commands/speckit.wrapup.finish.md
  version: 1.0.0
user-invocable: true
disable-model-invocation: false
---

## User Input

```text
$ARGUMENTS
```

Optional: a feature directory (e.g. `specs/001-headless-backend`).
If empty, use `feature_directory` from `.specify/feature.json`.

## Configuration

Read `.specify/extensions/wrapup/wrapup-config.yml` (and `local-config.yml` beside it, if present, which overrides):

- `adr_dir`: where ADRs go.
- `test_command`: empty means detect from the repo and say which command you chose.
- `post_edit_command`: empty means skip.
- `keep_globs`: extra paths in the feature dir to never delete.
- `commit_message`: used only if the user asks for a commit.

## Goal

Persistence model: **living spec** (https://github.github.com/spec-kit/how-to/persisting-specs.html).
After wrap-up, `spec.md` is the single contract for the feature and is edited first whenever behaviour changes.
Everything derived (plan, tasks, research, ...) is removed.
The known risk of this model is losing the *why* when derived files go, so durable rationale is first moved into ADRs.

End state of `<feature_dir>/`:

- `spec.md`: the living spec.
- Machine-consumed files that code, tests or build steps read at runtime (e.g. JSON Schemas under `contracts/`): **kept in place**.
  They are part of the contract, not supporting prose, and deleting them breaks the build.
  Plus anything matching `keep_globs`.
  Nothing else.
- Everything else: deleted.

Tests that no longer trace to the living spec are pruned too, so the suite describes the delivered feature.

Plus new files under `<adr_dir>/`.

## Steps

### 1. Preflight (stop and report if any fails)

- Resolve the feature directory.
  It must contain `spec.md`.
- `tasks.md` must have no unchecked `- [ ]` items.
  If it does, list them and stop.
  The feature is not done.
- `git status --porcelain` must be empty, so the whole wrap-up is recoverable with git.
  If not, tell the user to commit or stash first.
- Run `test_command`.
  If it fails, stop and report.

### 2. Inventory

List every file in the feature dir.
Classify each:

- **Core**: `spec.md`.
- **Source material** (read fully before anything is deleted): `plan.md`, `research.md`, `data-model.md`, `quickstart.md`, `contracts/*.md`, `checklists/*`, `tasks.md`.
- **Machine-consumed**: any file referenced from code, tests, build config or CI.
  Find them with `grep -rnF "<file name>" . --exclude-dir=.git --exclude-dir=specs -I`, excluding build output directories (also check compile-time includes such as `include_str!`, manifest-relative paths and `.github/`).
  Keep these.

### 3. Extract decisions into ADRs

Read all source material.
Create an ADR **only** for a decision that is at least one of: hard to reverse, non-obvious from the code, or chosen over real alternatives that someone might later re-propose.
Typical sources: `research.md` decisions and rejected alternatives, `plan.md` technology choices and deviations, `data-model.md` storage or identity choices.
Do not write ADRs for things the code states plainly or for routine choices.

Rules:

- One decision per file: `<adr_dir>/NNNN-kebab-title.md`, numbered sequentially from the highest existing number (start at `0001`).
- Format:

  ```markdown
  # NNNN. Title

  - Status: Accepted
  - Date: <date of wrap-up>
  - Feature: <feature dir name>

  ## Context
  The forces and constraints, in a few sentences.

  ## Decision
  What was chosen, stated as a fact.

  ## Alternatives considered
  Each rejected option and the reason it lost.

  ## Consequences
  What this makes easy, what it makes hard, what must stay true.
  ```

- Self-contained: no links to files that are about to be deleted.
  Copy the needed facts in.
- Do not duplicate: if an ADR already covers it, extend or supersede that one.
- If nothing qualifies, create no ADRs and say so.
  Do not invent decisions to fill the folder.

### 4. Rewrite `spec.md` as the living spec

Rewrite in place.
The living spec states **what the system does and must keep doing**, in terms a user or client can verify, and nothing about *how it was built*.

Keep and consolidate:

- Overview (present tense, no "this feature delivers").
- User scenarios with acceptance scenarios.
- Functional requirements (keep IDs stable so references survive) and edge cases.
- Key entities at the domain level.
- The client-facing contract: fold in the essential behaviour of `contracts/*.md` (operations, inputs, outputs, errors, CLI surface).
  Reference the kept schema files by relative path as the machine-readable definition.
- Success criteria.
- Clarification answers: fold each into the requirement it settles.
  The Q&A session log itself goes.

Remove:

- Header noise: `Feature Branch`, `Created`, `Input`, `Status: Draft`, "Clarifications" session headings, `[NEEDS CLARIFICATION]`, template comments, empty sections.
- Task and phase vocabulary, effort or priority bookkeeping that only mattered during delivery (keep P1/P2 on stories only if they still express real importance).
- Implementation detail: library, crate, algorithm, file layout, storage format, thresholds that are tuning rather than contract.
  Where it matters, it lives in an ADR; add a **Related decisions** section at the end linking `<adr_dir>/NNNN-*.md`.

Set the header to:

```markdown
# <Feature name>

**Status**: Living spec (delivered <date>)
**Origin**: <feature dir name>
```

Every requirement and scenario in the old spec must survive, be merged, or be consciously dropped.
After rewriting, diff old vs new and list anything dropped in the final report.

### 5. Verify before deleting

- Every machine-consumed file still exists and is not on the delete list.
- The new `spec.md` links resolve (ADRs, kept schemas).
- Re-run `test_command` if any non-feature file will change in step 6.
- Step 7 may delete tests; nothing in the new `spec.md` may rely on a test that is about to go.

### 6. Delete supporting files

Use `git rm -r` for tracked files, so the deletion is one reviewable change and history keeps the originals.
Delete every file inventoried as source material and not machine-consumed or kept by `keep_globs`, then any directory left empty.
Then delete `.specify/feature.json` with plain `rm -f` (it is gitignored), so the next feature cannot inherit a stale pointer to this one.
Do not touch anything else in `.specify/`, `specs/` of other features, or the constitution.

### 7. Prune tests that no longer deliver value

The suite grew while the feature was built, and iterations left tests that still pass but assert incidental behaviour the delivered feature never promised.
Judge each test against the **final** `spec.md`, the ADRs and the code as it stands, not against the plan it was written for.
Scope: tests added or changed on the feature branch (`git diff --name-only $(git merge-base HEAD <default branch>)..HEAD` over the test directories, plus manual test docs); leave older tests alone.

A test is a **deletion candidate** when it:

- pins incidental behaviour (an earlier iteration's wording, layout, threshold, internal structure or call order) that no FR, SC, scenario, edge case or ADR consequence asks for,
- is fully subsumed by another test that checks the same requirement at least as strongly.

**Keep** a test when it guards a requirement, scenario or edge case in the living spec, a "must stay true" consequence of an ADR, or a bug that was actually fixed.
When in doubt, keep it and mention it in the report.

Procedure:

1. List the candidates, each with the reason and the spec item (or lack of one) it was judged against.
2. If deleting a candidate would leave a requirement or scenario with no other test, keep it.
3. Only delete **atomic** tests: a whole test function, case or file that stands alone.
   Never edit, rewrite or loosen a test, and never touch shared helpers, fixtures or other tests.
   If removing a test would orphan something or needs any further edit, keep it and mention it in the report.
   Because removal leaves nothing else changed, this step needs no extra test run (step 8 runs the suite anyway).

### 8. Repair dangling references

Search the repo (excluding build output and `.git/`) for references to every deleted file, e.g.
`grep -rnE "plan\.md|tasks\.md|research\.md|data-model\.md|quickstart\.md|checklists/" . --exclude-dir=.git -I`
plus the names of any deleted contract files.

- README and docs links: repoint to `spec.md` (or the right ADR), or remove the link.
  If the deleted `quickstart.md` held the only build/run instructions, move the essentials into the README first (step 4 must not lose them).
- Source and test comments pointing at deleted docs (e.g. `data-model.md`, `research R10`, `quickstart scenario 3.1`, task ids like `T077`): repoint to the ADR or the spec's FR/SC/user story, or drop the pointer if the code already says it.
  Build a mapping from the old research/decision ids to the new ADR numbers first, apply it with a script restricted to comment lines (use `grep -I` to skip binary fixtures), then review the whole diff: mechanical remaps leave duplicated ids, empty parentheses and dangling `(` that need hand fixes.
- Run `post_edit_command`, since string literals in asserts may have changed.
- Re-run `test_command`.

### 9. Report

Output, briefly:

- ADRs created (number, title), or "none warranted".
- Files deleted; files kept and why.
- Tests removed, each with the reason; tests that were questionable but kept.
- Requirements/scenarios dropped or merged during the rewrite.
- References repaired.
- Test result.

Do **not** commit unless the user asked.
If they do ask: one commit using `commit_message` (with `{feature}` replaced), following the repo's own commit conventions (CLAUDE.md, contributing docs) for trailers and attribution.
Merging the branch is a separate decision; do not do it here.