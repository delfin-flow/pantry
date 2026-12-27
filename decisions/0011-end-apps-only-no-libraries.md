# 0011 — pantry manages end apps and tools only — never libraries or dependency trees

- **Date:** 2026-12-27
- **Status:** current

## Decision

**pantry's managed objects are end applications and tools.** It does not resolve, install,
pin, lock or report libraries or dependency trees: no dependency graph, no transitive
resolution, no library lockfile, no `depends` handling. A channel may technically carry
whatever its recipe pins — a pin file is facts — but pantry models only end apps: a Soar
package for a tool/application, an apt feed for a third-party source. Whatever a package
needs at run time is installed whole by the owning channel (apt resolves; Soar installs a
bundled package); pantry never walks that tree.

## Why

Dependency graphs belong to the channel owners, and pantry's whole value is that it does
not become a resolver. A company that wants a specific library build can put it in its own
channel or feed; pantry still only knows the end app.

## Consequences

- No dependency modelling in recipes, no tree in `pantry audit`, no library audit.
- Every pin (host config `[pin]`, company profile, recipe pins) names an end package.
- Version pinning awareness: Soar supports `soar install <pkg>@<version>`; apt can hold a
  package version via its own pinning/preferences — both are the channel owner's business,
  pantry only prints or reports the request.
