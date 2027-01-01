# Change specs

A change starts as a change spec in this folder: first the spec, then the implementation. [SPEC.md](../SPEC.md) describes the target and [ARCHITECTURE.md](../ARCHITECTURE.md) the current code; the specs here record how it got there.

## When a spec is needed

- **Needed:** features, changed behaviour, bug fixes, changes to the data model, architecture, build, CI or working rules.
- **Not needed:** typos, wording and other pure documentation fixes, dependency updates without code changes, version bumps for a release.

## Naming

- Features and other changes: `IM-nnnn-<slug>.md`
- Bug fixes: `FIX-nnnn-<slug>.md`
- `nnnn` is a four-digit number; each prefix counts on its own (next free number, never reused). Check open pull requests for numbers already taken.
- `<slug>` is 1–4 lowercase words joined by hyphens, e.g. `IM-0001-repository-setup.md`.
- Name the branch after the spec: `feature/IM-0001-repository-setup` or `fix/FIX-0001-example`.

## Status

`proposed` → `accepted` → `implemented` (or `rejected` / `superseded`)

The status is the `status` field in the front matter at the top of the spec, before the heading. The maintainer's project dashboard lists every spec with `proposed` or `accepted` there, so change the field when the status changes. Optional fields: `priority` (`high` or `medium`, shown first; leave it out for normal) and `updated` (last status change, `YYYY-MM-DD`).

| Status | Meaning |
|---|---|
| `proposed` | ready for review and discussion |
| `accepted` | approved; an explicit request to implement counts as approval |
| `implemented` | implemented and locally checked |
| `rejected` | declined |
| `superseded` | replaced by another spec; name it in the text |

## Template

Leave out sections that do not apply. A spec for a bug fix can be short: symptom, cause, fix, how it is tested.

```markdown
---
status: proposed
updated: YYYY-MM-DD
---

# IM-nnnn: Title

- **Type:** Feature | Change | Fix

## Summary
One paragraph: what changes for the user.

## Motivation
Why this is worth doing.

## Scope
What is in, and what is explicitly out.

## Behaviour
What the user sees and does: commands, output, defaults.

## Technical approach
How it fits the architecture: modules, data flow.

## Privacy and security
What is newly read, stored, logged or sent, and how that was checked.

## Decisions
Agreed choices and their reasons.

## Acceptance criteria
Checkable statements that define "done".

## Open questions
Decisions still to make.

## Doc updates
Which documents change, see AGENTS.md.
```
