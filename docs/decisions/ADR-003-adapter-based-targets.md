# ADR-003: Adapter-Based Target Support

Status: accepted (guide v0.1.0, §7/§25). Date: 2026-12-20.

Decision: All target-specific functionality is implemented behind
adapters. Core and engines never import target implementation details.

Reason: Prevent core coupling to any one shell or compositor. Portability
is capability-based and reported per feature
(native / adapted / partial / unsupported / unknown), never as a single
misleading percentage.

Consequences: SDK contracts and capability definitions require careful
versioning. Version support is claimed only for upstream versions actually
tested.
