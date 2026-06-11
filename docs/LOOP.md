# Nexus Development Loop — LOOP.md

> **Loop engineering applied to building Nexus itself.**
> "You don't prompt the agent. You design the loop that does." — Addy Osmani / Boris Cherny

## The Loop Primitives (mapped to Nexus development)

| Loop Primitive | Job | Nexus Implementation |
|---------------|-----|---------------------|
| **Automations** | Discovery + triage on a schedule | `cargo test` (every save), `cargo clippy -- -D warnings` (pre-commit), CI on push |
| **Worktrees** | Safe parallel execution | TDD: RED phase (test) → GREEN phase (minimal code) → REFACTOR phase (optimize). Each phase isolated. |
| **Skills** | Persistent project knowledge | `SKILL.md` codifies conventions. The agent reads it every session. No re-explaining. |
| **Plugins/Connectors** | Reach into real tools | MCP tools (codegraph_explore, codegraph_search, etc.) auto-discoverable. Git hooks. |
| **Sub-agents** | Maker/checker split | Test agent writes assertions. Implementation agent satisfies them. Review agent runs clippy+tests. |
| **Memory/State** | Durable spine outside conversation | `STATE.md` tracks what's built, what's pending, what failed. Outlasts any single session. |

## The Nexus Build Loop

```
┌──────────────────────────────────────────────────────────────┐
│                    AUTOMATION: Cargo test on save            │
│                                                              │
│  ┌─────────────┐    ┌──────────────┐    ┌──────────────┐   │
│  │  DISCOVERY   │───▶│  IMPLEMENT   │───▶│   VERIFY     │   │
│  │  Read STATE  │    │  TDD: RED    │    │  cargo test  │   │
│  │  Pick next   │    │  → GREEN     │    │  cargo clippy│   │
│  │  feature     │    │  → REFACTOR  │    │  Check STATE │   │
│  └─────────────┘    └──────────────┘    └──────────────┘   │
│         ▲                                       │            │
│         │              ┌──────────────┐         │            │
│         └──────────────│   MEMORY     │◀────────┘            │
│                        │  Update      │                      │
│                        │  STATE.md    │                      │
│                        └──────────────┘                      │
└──────────────────────────────────────────────────────────────┘
```

## Phase Gating: L1 → L2 → L3 Rollout

| Phase | Gate | What Moves |
|-------|------|------------|
| **L1 — Signal** | Test suite passes | Feature code written, tests green |
| **L2 — Assisted** | Clippy clean + integration tests pass | Feature is verified, no warnings |
| **L3 — Unattended** | Full CI green + manual review | Feature merged, ready for release |
