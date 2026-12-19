# Feature Wrap-up Extension

Implements the Spec Kit [living spec](https://github.github.com/spec-kit/how-to/persisting-specs.html) persistence model for a finished feature.

## Command

| Command | Description |
|---------|-------------|
| `speckit.wrapup.finish` | Rewrite `spec.md` into a living spec, extract durable decisions into ADRs, delete plan/tasks/research/etc., prune tests that no longer trace to the spec, repair dangling references |

Invoke with an optional feature directory (`specs/001-foo`); default is `feature_directory` from `.specify/feature.json`.
There are no hooks: wrap-up is deliberate and manual.

## Preconditions

- `tasks.md` has no open items.
- Git working tree is clean, so the whole wrap-up is one reviewable, revertable change.
- The test command passes.

## End state

- `spec.md`: the living spec.
- Machine-consumed files (e.g. JSON Schemas read by code or tests): kept.
- `<adr_dir>/NNNN-*.md`: one ADR per decision that is hard to reverse, non-obvious or contested.
- Everything else in the feature directory: removed with `git rm`.
- Tests that no longer deliver value for the landed feature (duplicate coverage, or pinning incidental behaviour no requirement asks for) are deleted whole, provided every requirement stays covered.

## Configuration

`.specify/extensions/wrapup/wrapup-config.yml`: `adr_dir`, `test_command`, `post_edit_command`, `keep_globs`, `commit_message`.
