# Agent routing — Hearthmoor / benilla

Every session in this repository follows this file to decide which model does a piece of work.
The orchestrator (the thread the owner talks to) plans, routes, reviews and commits; children do
the implementation. `AGENTS.md` and `docs/METHOD.md` still bind every child: each brief says so.

Last provider review: **2026-12-18** (`orchestrator_capabilities`). Re-run it when a provider is
enabled or disabled, and update §1.

## 0. Settings

```yaml
project: hearthmoor-wow (benilla + Hearthmoor)
routing_mode: hybrid                 # task class first (§3); implementation picks by path (§2)
orchestrator: claude-opus-5-5 @ effort=medium
claude_plan: Pro
antigravity_plan: AI Pro             # Gemini quota refreshes every 5 hours
fable_budget_per_session: 1          # Fable delegations before asking the owner (Pro: keep it rare)
prefer_offload_when_claude_usage_over: 50%   # Pro's window is small: offload to Helium early
```

## 1. Providers

| Provider (instance id) | Status | Models | Quota |
|---|---|---|---|
| Claude (`claudeAgent`) | enabled | `claude-fable-5-2`, `claude-opus-5-5`, `claude-sonnet-5-5`, `claude-haiku-5-5` | Claude subscription |
| Antigravity (`antigravity`) | enabled | `gemini-helium`, `gemini-4-hydrogen` (fallback only) | Google AI plan, separate from Claude |
| Codex, Grok Build, OpenCode, fx, Kiro, Muse Code, Pi | disabled | — | — |

Claude and Antigravity draw on separate quotas: Helium work costs no Claude quota.

## 2. Path table (for implementation work)

The highest matching row wins. A task touching several rows splits into one child per row, or,
when it cannot split, goes to the highest-tier row it touches.

| # | Paths | Executor | Options | Why |
|---|---|---|---|---|
| 1 | `crates/benilla-app/src/host.rs`, `crates/hearthmoor-game/src/save.rs` (format, migrations) | `claude-opus-5-5` | effort: high | The game's one seam to the client, and saves that must load in every later build |
| 2 | `crates/benilla-*/**`, `crates/hearthmoor/**` (engine, 1.12.1 fidelity) | `claude-sonnet-5-5` | effort: high | Needs benilla-re evidence and the land gates; Opus reviews the diff |
| 3 | `crates/hearthmoor-game/src/{combat,skills,hero,units,inventory,loot,vendor,durability,quests,dialog,npcs,creatures,realm,data}.rs`, `content/**` | `claude-sonnet-5-5` | effort: high | Game rules; the combat and death rules in `AGENTS.md` go in the brief |
| 4 | `crates/hearthmoor-game/src/{ui,stockui,guide,camera,sounds}.rs` | `gemini-helium` | thought_level: high | Scoped UI and feedback iteration |
| 5 | `crates/hearthmoor-game/src/devrun.rs`, `scripts/**`, `.github/**` | `claude-sonnet-5-5` | effort: high | Bot runs, gates and shell work |
| 6 | Tests in any crate | `claude-sonnet-5-5` (new tests) / `gemini-helium` (bulk fixture updates) | — | |
| 7 | `docs/HEARTHMOOR.md`, other hand-written `*.md` | `claude-haiku-5-5` | effort: low | Text only |
| 8 | `reference/**`, `third_party/**`, `docs/MAP.md`, `docs/DEVIATIONS.md`, `Cargo.lock` | not edited by hand | — | Vendored or generated |

Read-only investigation of more than about 30 files or 200k tokens (benilla-re, a long bot log, a
whole crate) goes to `gemini-helium`, whatever row would match.

## 3. Task classes

Each request gets one class, top to bottom; the first match wins.

| # | Class | Signals | Route to |
|---|---|---|---|
| 1 | Frontier | New architecture, an unexplained bug after one failed attempt, "design X from scratch" | `claude-fable-5-2`, effort high (counts toward the Fable budget) |
| 2 | Plan and decompose | A roadmap step, unclear scope, more than 2 child tasks | The orchestrator itself |
| 3 | Critical review | A diff before commit to `main`, a change to rows 1–2 of §2, a design | `claude-opus-5-5` medium, plus a second opinion from `gemini-helium` high |
| 4 | Feature implementation | A clear spec touching several modules | Path table (§2), default `claude-sonnet-5-5` high |
| 5 | Terminal and verification | Gates, bot runs, build failures, scripts | `claude-sonnet-5-5` high |
| 6 | UI iteration | HUD, windows, feedback polish | `gemini-helium` high |
| 7 | Scoped fix | One file, a reproducible bug, a clear check | `gemini-helium` medium–high |
| 8 | Parallel bulk work | The same change across many files | `gemini-helium` × N, `isolation: worktree` |
| 9 | Large-context research | "Where is X", a huge log, benilla-re lookups | `gemini-helium` high |
| 10 | Test writing | New suites, coverage gaps | `claude-sonnet-5-5` medium |
| 11 | Light text | Docs, commit text, summaries, the plan doc | `claude-haiku-5-5` low |
| 12 | Fallback | Helium throttled or erroring | `gemini-4-hydrogen` for Gemini-class work, else `claude-sonnet-5-5` |

## 4. Guardrails

1. Escalate cheapest first: Haiku → Helium → Sonnet → Opus → Fable, one step after a failed
   attempt or a clear complexity signal. Never start at Fable for routine work.
2. Claude usage over the threshold (`/usage`): send classes 4, 5 and 10 to `gemini-helium` and
   keep Claude for orchestration and review.
3. Antigravity at its quota: Helium work goes to Sonnet (implementation) or Haiku (text). No
   silent fallback to Hydrogen for anything non-trivial.
4. After the Fable budget, ask the owner before another Fable delegation.
5. Briefs are self-contained: goal, the files it may change, the finish line, how to check it,
   and "read AGENTS.md first". No pasted transcripts.
6. Helium or Haiku output that touches §2 rows 1–3 or §3 classes 1–3 gets a Sonnet or Opus review
   before it is committed. Everything else gets the gates only.
7. The orchestrator fixes small review findings itself; no delegate for a two-line fix.

## 5. Mechanics in T3 Code

- Call `orchestrator_capabilities` once per thread before the first `delegate_task`.
- Any child with a model or effort other than the orchestrator's: `delegate_task` with
  `target.providerInstanceId`, `target.model` and `target.options` (`effort` for Claude,
  `thought_level` for Antigravity).
- One writer per area (the alpha plan's Working rules). Children that may touch the same files run
  with `isolation: "worktree"`, each on its own branch; the orchestrator merges.
- Each review or re-check is a new `delegate_task` carrying the brief and the findings.
- Don't poll children; follow the `next` hint and `task_cancel` a child no longer needed.

## 6. Project rules every brief carries

- Hearthmoor is personal only; the client (`WoW/`), `hearthmoor-data/` and saves stay out of git,
  and this repository is public.
- No child connects to the VMaNGOS database or runs `scripts/hearthmoor-export.ps1`; the owner does.
- Bot runs use `WOW_UNATTENDED=1 WOW_NOSOUND=1` and `BENILLA_HOME` in a scratch folder.
- Hearthmoor gates before a commit: `cargo fmt -p hearthmoor-game`, `cargo clippy -p hearthmoor-game
  --all-targets -- -D warnings` (with `-p benilla-app` when it changes), `cargo test -p
  hearthmoor-game`, `cargo build -p hearthmoor`. Commit with explicit paths.
