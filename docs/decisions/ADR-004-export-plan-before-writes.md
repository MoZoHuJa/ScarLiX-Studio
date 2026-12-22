# ADR-004: Export Plan Before Filesystem Writes

Status: accepted (guide v0.1.0, §8/§18/§25). Date: 2026-12-20.

Decision: Adapters produce an immutable export plan; the core reviews it,
enforces destination policy, shows diff/warnings, and writes only after
explicit user approval.

Reason: Prevent accidental configuration damage and make every change
reviewable. Preview never mutates live desktop configuration.

Consequences: Export is a two-stage API (plan/apply). Plans record source
project and adapter versions, file hashes, warnings and required
permissions, and are re-verified before applying.
