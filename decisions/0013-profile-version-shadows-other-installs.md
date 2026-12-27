# 0013 — the profile's version shadows other installed copies (reported, never removed)

- **Date:** 2026-12-27
- **Status:** current

## Decision

A profile pin's version wins over any other installed copy of the same package. When the
resolution source is Soar (installed at the pinned version, or installed by
`profile apply`), an installed **apt** copy is reported as **shadowed**:
`shadowed: apt <version> (remove manually: sudo apt-get remove <pkg>)`. When the resolution
source is apt (the pin's version only exists there, or is already installed from apt), an
installed **Soar** copy is reported shadowed with `remove manually: soar remove <pkg>`.
Pantry only informs — it never removes packages (that stays the owner's / the human's
action). `pantry profile apply` still applies the profile's version and exits 0 when the
delegate succeeded; `pantry status` shows the same shadow note.

## Why

The profile is the company policy and outranks what happened to be installed earlier.
Leaving a second copy in place is a real conflict (PATH/command resolution), so it must be
visible; removing it is a package operation owned by apt or Soar, not pantry.

## Consequences

- `PinStatus` carries `shadowed: Vec<Shadow>`; the decision lives in the pure `decide()`
  function (unit-tested); `plan_line()` renders the shadow suffix; `profile apply --dry-run`
  and `status` both show it.
- Refines decision 0012 (no change to precedence, signing or commands).
