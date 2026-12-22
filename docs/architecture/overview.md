# Architecture Overview

Source of truth: ScarLiX Studio Technical Architecture, Engineering and
SDK Implementation Guide v0.1.0. This file records the shape of the system;
the guide remains authoritative for detail.

## Flow

```text
Svelte UI
   |  typed Tauri commands / events
Application Commands
   |
Core Services
   +--> Project Manager        +--> Compatibility Engine
   +--> SUDP Validator         +--> Adapter Registry
   +--> Theme/Widget/Plugin    +--> AI Orchestrator
        Engines
   |
Adapter API
   +--> Noctalia / Waybar / Quickshell / DMS / Hyprland / Niri / community
   |
Export Plan -> Validation -> User Approval -> Output Directory
```

## Dependency rules (non-negotiable)

1. Core must not depend on a concrete adapter, and core modules must not
   import Noctalia, Waybar, Hyprland, Niri, Quickshell or DMS details.
2. Engines may depend on core domain types, never on a target
   implementation.
3. Adapters may depend on core types and SDK contracts only.
4. The frontend talks to Rust through defined commands/events; it never
   writes arbitrary paths and never gets unrestricted shell execution.
5. AI may propose or transform content but cannot bypass validators or
   approval gates.
6. Exporters produce an immutable export plan first; writing files is a
   separate approved operation. No adapter mutates live desktop
   configuration during preview.
7. Package installation is separate from export generation.

## Terminology

Compositor (Niri, Hyprland, Sway) ≠ desktop shell/panel (Noctalia, Waybar,
DankMaterialShell) ≠ shell framework (Quickshell) ≠ toolkit (GTK, Qt).
An adapter represents one specific integration contract: a Niri adapter is
not a Noctalia adapter.

## Planned stack

| Layer | Technology |
|---|---|
| Desktop runtime | Tauri 2 |
| Frontend | Svelte 5 + TypeScript |
| Backend / core | Rust (business logic, filesystem safety, validation, deterministic export) |
| Schema | JSON Schema (SUDP, manifests) |
| Serialization | Serde |
| Editor | Monaco (lazy-loaded, editor views only) |
| Tests | cargo test, Vitest + Testing Library, Playwright/Tauri E2E |

Versions are pinned only after verifying current stable releases and
compatibility at bootstrap time.

## Milestones

A Foundation → B SUDP → C Theme Engine → D Adapter SDK + Noctalia →
E Widgets/Plugins → F AI/Packages. MVP is a narrow vertical slice:
Tauri app, SUDP project create/open/save/validate, theme token editing,
verified Noctalia theme export with preview and warnings. Plugin Studio,
Widget Studio, AI and package distribution are not MVP prerequisites.
