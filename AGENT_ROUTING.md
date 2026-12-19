# Agent routing — Hearthmoor / benilla

Every session in this repository follows this file to decide which model and quota pool does a
piece of work. The orchestrator (the thread the owner talks to) plans, routes, reviews and commits;
children do the implementation. `AGENTS.md` and `docs/METHOD.md` still bind every child: each brief
says so.

Last provider review: **2026-12-18** (`orchestrator_capabilities`). Re-run it whenever you enable
another provider or change plans, and update §1.

## 0. Project settings

```yaml
project: hearthmoor-wow (benilla + Hearthmoor)
routing_mode: hybrid                             # task class first (§3); implementation picks by path (§2)
orchestrator: gemini-4-neon @ thought_level=high # at most ONE claude-opus-5-5 orchestrator at a time (§4.0)
claude_plan: Pro
antigravity_plan: AI Pro                         # Pool B Gemini refreshes every 5h; Pool C partner Claude separate
antigravity_claude_pool: reserve                 # Pool C is small: one short Opus review, nothing long (§4.0)
fable_budget_per_session: 0                      # Use Gemini 4 Carbon (Pool B) first; ask owner before Fable
offload_claude_direct_over: 50%                  # Pool A pressure valve (Pro's 5h window is small) — see §4
offload_antigravity_gemini_over: 70%             # Pool B pressure valve — see §4
```

## 1. Provider & quota-pool inventory

The two enabled subscriptions expose **three independent quota pools**. Spreading work across all
three maximizes throughput without hitting limits:

| Pool | Provider (`providerInstanceId`) | Available models (`model` id) | Quota structure |
|---|---|---|---|
| **Pool A** | Claude (`claudeAgent`) | `claude-fable-5-2`, `claude-opus-5-5`, `claude-sonnet-5-5`, `claude-haiku-5-5` *(legacy snapshots excluded)* | Direct Claude Pro subscription (5-hour window + weekly cap). `claude-fable-5-2` may require separate usage credits. |
| **Pool B** | Antigravity — Native Gemini (`antigravity`) | `gemini-4-carbon`, `gemini-4-neon`, `gemini-pro-orchestrator-neon`, `gemini-pro-orchestrator`, `gemini-helium`, `gemini-4-hydrogen` | Antigravity Gemini pool (5-hour + weekly refresh on AI Pro). All Gemini models share Pool B. |
| **Pool C** | Antigravity — Partner Claude (`antigravity`) | `claude-opus-5-5`, `claude-sonnet-5-5` | **Separate partner quota pool** inside Antigravity (draining Pool A or Pool B does not drain Pool C). **Very small**: on 2026-12-19 an Opus review hit its 5-hour cap after about 3 minutes, and a Sonnet bot run used up the weekly cap (reset about 2026-12-26). A reserve for one short Opus review, never for long runs. |
| — | Codex, Grok Build (`cursor`), OpenCode, fx, Kiro, Muse Code, Pi | — | Disabled |

## 2. Path table (for implementation work)

When §3 classifies a request as implementation, inspect which paths it touches and use the
**highest-ranked** matching row. A task touching several rows splits into one child per row, or,
when it cannot split, routes to the higher-tier row.

| # | Paths | Primary executor (Pool) | Spillover / backup (Pool) | Options | Why |
|---|---|---|---|---|---|
| 1 | `crates/benilla-app/src/host.rs`, `crates/hearthmoor-game/src/save.rs` (format, migrations) | `gemini-4-neon` (B) **or** `claude-opus-5-5` (A) | Cross-check with the other; `claude-opus-5-5` (C) | Neon: `thought_level: high` / Opus: `effort: high` | The game's one seam to the client, and saves that must load in every later build |
| 2 | `crates/benilla-*/**`, `crates/hearthmoor/**` (engine, 1.12.1 fidelity) | `gemini-4-neon` (B) *(or `gemini-pro-orchestrator-neon` for multi-file features)* | `claude-sonnet-5-5` (A → C) | Neon: `thought_level: high` / Sonnet: `effort: high` | Needs `benilla-re` evidence and the land gates; Opus/Neon cross-reviews the diff |
| 3 | `crates/hearthmoor-game/src/{combat,abilities,effects,skills,hero,units,inventory,loot,vendor,durability,quests,dialog,npcs,creatures,realm,data}.rs`, `content/**` | `gemini-4-neon` (B) *(complex/multi-file)* / `gemini-pro-orchestrator-neon` (B) *(self-contained feature)* | `claude-sonnet-5-5` (A → C) | Neon: `thought_level: high` / Sonnet: `effort: high` | Core game rules; the combat and death rules in `AGENTS.md` go in every brief |
| 4 | `crates/hearthmoor-game/src/{ui,stockui,guide,camera,sounds}.rs` | `gemini-helium` (B) | `claude-sonnet-5-5` (A → C) | `thought_level: high` | Scoped UI and feedback iteration at low quota burn |
| 5 | `crates/hearthmoor-game/src/devrun.rs`, `scripts/**`, `.github/**` | `claude-sonnet-5-5` (A) | `claude-sonnet-5-5` (C) → `gemini-4-neon` (B) | Sonnet: `effort: high` / Neon: `thought_level: high` | Bot runs, gates, PowerShell/Python tooling and terminal work |
| 6 | Tests in any crate | `claude-sonnet-5-5` (A) *(new suites/flaky CI)* / `gemini-helium` (B) *(bulk fixtures/unit tests)* | `claude-sonnet-5-5` (C) | Sonnet: `effort: medium` / Helium: `thought_level: medium` | Splits test load across Pools A and B by complexity |
| 7 | `docs/HEARTHMOOR.md`, other hand-written `*.md` | `claude-haiku-5-5` (A) | `gemini-helium` (B) | Haiku: `effort: low` / Helium: `thought_level: medium` | Text only; saves higher tiers for coding |
| 8 | `reference/**`, `third_party/**`, `docs/MAP.md`, `docs/DEVIATIONS.md`, `Cargo.lock` | Not edited by hand | — | — | Vendored or generated |

**Large-context override:** Any read-only investigation covering >30 files or >200k tokens
(`benilla-re`, a long bot log, a whole crate) routes to Pool B (`gemini-helium` for fast lookups
and log scans; `gemini-4-neon` for architectural synthesis), regardless of path.

## 3. Task classes

The orchestrator classifies each request into **one** class from top to bottom (first match wins).

| # | Task class | Signals | Primary route (Pool) | Escalation / spillover (Pool) | Options |
|---|---|---|---|---|---|
| 1 | **Extreme frontier / unknown-cause failure** | Novel architecture from scratch, major migration, bug unresolved after 2 attempts, full-repo concurrency/security audit | `gemini-4-carbon` (B, 1M context, included quota) | `claude-fable-5-2` (A, only with owner approval when `fable_budget_per_session: 0`) | Fable: `effort: high` (`xhigh` if stuck) |
| 2 | **Plan & decompose** | Roadmap step, unclear scope, anything spawning >2 child tasks | **T3 Orchestrator itself** (`gemini-4-neon` B or `claude-opus-5-5` A) | — | Don't delegate top-level planning |
| 3 | **Critical review & security check** | Pre-merge PR review, changes to §2 rows 1–2 (`host.rs`, `save.rs`, engine), design review | **Cross-provider pair:** `claude-opus-5-5` (A → C) **+** `gemini-4-neon` (B) | `gemini-4-carbon` (B) for full-repo audits | Opus: `effort: medium` / Neon: `thought_level: high` |
| 4 | **Self-contained multi-file feature** | Clear feature goal needing internal planning + coding + test loop across several files | `gemini-pro-orchestrator-neon` (B) | `gemini-pro-orchestrator` (B, Carbon planner) for high ambiguity; `claude-sonnet-5-5` (A → C) | *(none needed)* |
| 5 | **Complex refactor / multi-file debugging / core rules** | Cross-module refactor, tricky reproducible bug, §2 row 3 work | `gemini-4-neon` (B) | `claude-sonnet-5-5` (A → C) or `claude-opus-5-5` (A → C) for stubborn loops | `thought_level: high` (`xhigh` for hard bugs) |
| 6 | **Terminal / CI / gates / scripts** | Build failures, `devrun.rs`, `scripts/**`, PowerShell/Python tooling | `claude-sonnet-5-5` (A) | `claude-sonnet-5-5` (C) → `gemini-4-neon` (B) | `effort: high` |
| 7 | **UI iteration** | HUD, windows, tooltips, feedback polish (§2 row 4) | `gemini-helium` (B) | `claude-sonnet-5-5` (A → C) | `thought_level: high` |
| 8 | **Scoped edit / single-module fix** | One file or module, clear acceptance check | `gemini-helium` (B) | `gemini-4-neon` (B) or `claude-sonnet-5-5` (A) | `thought_level: medium`–`high` |
| 9 | **Parallel bulk work** | Same change across N files, codemods, mass fixture updates | `gemini-helium` × N (`isolation: "worktree"` if overlapping) (B) | `claude-haiku-5-5` (A) for purely mechanical edits | `thought_level: medium` |
| 10 | **Large-context research (200k–1M tokens)** | "Where is X", huge bot log, `benilla-re` lookups | `gemini-helium` (B, fast scan) / `gemini-4-neon` (B, deep synthesis) | `gemini-4-carbon` (B, systemic architecture analysis) | `thought_level: high` |
| 11 | **Test writing** | New integration/unit suites, coverage gaps | `claude-sonnet-5-5` (A) *(complex)* / `gemini-helium` (B) *(repetitive/fixtures)* | `claude-sonnet-5-5` (C) | Sonnet: `effort: medium` / Helium: `thought_level: medium` |
| 12 | **Light text / mechanical** | Docs, commit/PR text, summaries, plan updates, lint fixes | `claude-haiku-5-5` (A) | `gemini-helium` (B) | Haiku: `effort: low` / Helium: `thought_level: medium` |
| 13 | **Model outage fallback** | Helium errors/unavailable (not a Pool B quota cap) | `gemini-4-hydrogen` (B) for Helium-class work | Pool A (`claude-sonnet-5-5` / `claude-haiku-5-5`) if Pool B quota is exhausted | `thought_level: high` |

## 4. Three-pool usage-limit guardrails

0. **Where Pool A actually goes (measured 2026-12-19).** The children already run mostly on Pool B.
   Pool A is drained by the long Opus threads the owner talks to: every turn resends the whole
   conversation, so a turn late in a 900-turn thread costs many times a turn in a fresh one.
   - **Fresh thread per milestone.** When a milestone lands (merged, plan doc updated), the
     orchestrator stops and the owner opens a new orchestrator thread with a short handoff: the
     plan doc link, the branch, the last commit, the next step. Don't carry one orchestrator
     thread across days. An orchestrator that reaches roughly 300 turns says so and offers the
     handoff text.
   - **At most one Opus orchestrator at a time.** Every other top-level thread runs on
     `gemini-4-neon` (Pool B, `thought_level: high`). Keep the Opus thread for planning, design
     and final review, where the model matters most.
   - **Pool C is a reserve, not a spillway.** It is too small for terminal or bot-run work (see
     §1). Spend it only on one short Opus review when Pool A is hot; when it reports a quota
     error, route to Pool B and don't retry Pool C until its reset.

1. **Cheapest-first escalation ladders:**
   - **Antigravity Gemini (Pool B):** `gemini-helium` → `gemini-pro-orchestrator-neon` → `gemini-4-neon` (`high` → `xhigh`) → `gemini-4-carbon`
   - **Claude (Pool A → Pool C):** `claude-haiku-5-5` → `claude-sonnet-5-5` → `claude-opus-5-5` → `claude-fable-5-2`
   - Move up one rung only after a **failed attempt** or a clear complexity signal (§3 rows 1, 3, 5).
2. **Pool A pressure valve (Direct Claude > `offload_claude_direct_over` or rate-limited):**
   - **Step 1 (shift to Gemini):** Route implementation, refactoring, CI, scripts and tests to **Pool B** (`gemini-4-neon`, `gemini-pro-orchestrator-neon`, `gemini-helium`), and keep Pool A strictly for Haiku and the one Opus orchestrator.
   - **Step 2 (reserve):** A critical Opus review may go to **Pool C** (`providerInstanceId: "antigravity"`) if it has quota left; otherwise `gemini-4-neon` reviews alone.
3. **Pool B pressure valve (Antigravity Gemini > `offload_antigravity_gemini_over` or rate-limited):**
   - Remember that **Helium, Hydrogen, Neon, Carbon, and Orchestrator all share Pool B**—falling back from Helium to Hydrogen does *not* bypass a Pool B cap.
   - Shift implementation/UI/scoped fixes to `claude-sonnet-5-5` (Pool A → Pool C), complex refactors/reviews to `claude-opus-5-5` (Pool A → Pool C), and mechanical work to `claude-haiku-5-5` (Pool A).
4. **Protect Pool C (Antigravity partner Claude):**
   - Pool C is the smallest pool (§1, §4.0). Never send it bot runs, builds, terminal loops or anything `gemini-helium`, `gemini-4-neon` or `claude-haiku-5-5` can handle.
5. **Fable credit guardrail:**
   - Default to `gemini-4-carbon` (Pool B, included quota) for frontier architecture/audits first. Ask the owner before delegating to `claude-fable-5-2`.
6. **Keep child briefs tight and self-contained:**
   - Children start with no parent history. Send goal, allowed files, finish line, acceptance checks, and "read `AGENTS.md` first" rather than pasting transcripts.
7. **Verification follows risk:**
   - Helium/Haiku diffs touching §2 rows 1–3 or §3 rows 1, 3, 5 always get a **cross-provider** review (Opus or Neon) before commit/merge. Everything else gets the gates only.
8. **Fix small review findings in the orchestrator.** Don't spin up a new delegate for a two-line fix.

## 5. Mechanics in T3 Code

- Call `orchestrator_capabilities` once per thread before the first `delegate_task`.
- **Same provider, same model & options:** use the provider's native subagent tool.
- **Different provider, different model/options, or separate checkout (`isolation: "worktree"`):** use `delegate_task` with `target.providerInstanceId`, `target.model`, and `target.options` (`effort` for Pool A Claude; `thought_level` for Pool B Gemini where supported; omit `options` for Pool C Claude, Carbon, and Orchestrator).
- **One writer per area:** children that may touch the same files run with `"isolation": "worktree"`, each on its own branch; the orchestrator merges.
- **Reviews and re-checks:** always launch a **new** `delegate_task` carrying the brief and findings—never reuse `t3_thread_send`.
- **No polling:** follow the `next` hint returned by `delegate_task`, and `task_cancel` any child no longer needed.

## 6. Machine budget (the owner's workstation)

8 cores / 16 threads, 31 GB RAM, the repo on an NVMe SSD, T3 worktrees on another. **RAM is the
limit, not CPU**: rustc on this workspace takes a lot of memory per job, and when RAM runs out
Windows pages to disk and every thread slows at once. Measured 2026-12-19: 10 worktrees building
together left 0 GB free with the CPU at 94%. The orchestrator enforces these rules when it routes:

1. **At most 3 children compile at once.** A child that builds, tests or runs the game takes a
   slot. Research, review, planning and text children take none and are not limited. When all
   three slots are busy, queue the next code task instead of starting it.
2. **Check before launching a builder.** Run
   `(Get-CimInstance Win32_OperatingSystem).FreePhysicalMemory/1MB` (free GB). Under 6 GB, don't
   start another builder; wait for a running child to finish.
3. **Build only what you changed.** Use `-p hearthmoor-game` / `-p hearthmoor` (plus `-p
   benilla-app` when it changes), as in the gates in §7. Run the workspace gates
   (`scripts/gates.sh`, `--workspace`) only on a land, and only one at a time on the machine.
4. **Gates run once per round,** with the output `tee`d to a file that you grep. Don't run
   `cargo test` in a retry loop or rerun a gate whose inputs haven't changed.
5. **Reuse worktrees.** A new worktree starts with an empty `target/`, so its first build is
   cold (tens of GB and many minutes). Send follow-ups on the same branch to the thread or
   worktree that already built it. Text-only and research tasks never get a worktree.
6. **Remove a worktree once its branch has merged** (`git worktree remove <path>`). That deletes
   its `target/`, often 20-50 GB. Don't keep idle worktrees "just in case".
7. **Game windows:** bot runs count against the compile slots in rule 1, and the machine runs
   at most 3 game processes at once. `scripts/balance-run.ps1 -Parallel` stays at 3 or below,
   and no other child runs `-Parallel` above 1.
8. **Long runs go in the background** (bot runs, full gates), and the child waits on the
   completion notice instead of polling.

## 7. Project rules every brief carries

- Hearthmoor is personal only; the client (`WoW/`), `hearthmoor-data/` and saves stay out of git,
  and this repository is public.
- No child connects to the VMaNGOS database or runs `scripts/hearthmoor-export.ps1`; the owner does.
- Bot runs use `WOW_UNATTENDED=1 WOW_NOSOUND=1` and `BENILLA_HOME` in a scratch folder.
- The machine budget in §6: build only the crates you changed, run gates once per round, keep
  `-Parallel` at 3 or below, and run long jobs in the background.
- Hearthmoor gates before a commit: `cargo fmt -p hearthmoor-game`, `cargo clippy -p hearthmoor-game
  --all-targets -- -D warnings` (with `-p benilla-app` when it changes), `cargo test -p
  hearthmoor-game`, `cargo build -p hearthmoor`. Commit with explicit paths.
