# ADR-002: SUDP as Canonical Project Format

Status: accepted (guide v0.1.0, §6/§25). Date: 2026-12-20.

Decision: Use a versioned, JSON-based ScarLiX Universal Desktop Project
(SUDP) format. SUDP is ScarLiX's own format, not an industry standard.

Reason: Human-readable, portable, easy to validate across languages.
Relative asset paths only; no secrets; opening a project never executes
code.

Consequences: ScarLiX owns schema evolution, migrations and compatibility
guarantees. Unsupported major versions are rejected; unknown extension
data is preserved where feasible; projects are never silently rewritten
on open.
