#!/usr/bin/env python3
"""Reads the balance CSVs Hearthmoor's quest bot writes (HEARTHMOOR_BALANCE) and prints a table per
quest and a summary per run, flagging what looks off.

    python scripts/balance-report.py target/balance/<stamp>

Reads every <stamp>-quests.csv and <stamp>-run.csv in the folder (standard library only), and
schedule.csv (each run's real start and end, written by balance-run.ps1) when there is one, to show
how long the batch took and how much the runs overlapped. Flags a
quest whose median game time is over SLOW_MEDIAN_S, or that killed the hero more than
MAX_DEATHS times in any run. Exit status 0 whatever the flags; 2 when there is nothing to read.
"""

import csv
import re
import statistics
import sys
from pathlib import Path

SLOW_MEDIAN_S = 300.0  # five game minutes
MAX_DEATHS = 1  # more than this in one run flags the quest
STALL_RATIO = 2.0  # real time over this many times game time / speed means the process stalled


def read_rows(folder, suffix):
    rows = []
    for path in sorted(folder.glob(f"*-{suffix}.csv")):
        with path.open(newline="", encoding="utf-8") as f:
            rows.extend(csv.DictReader(f))
    return rows


def clock(seconds):
    seconds = int(round(seconds))
    return f"{seconds // 60}:{seconds % 60:02d}"


def table(header, rows, left=1):
    """Prints `rows` under `header`, the first `left` columns left-aligned, the rest right."""
    cells = [header] + [[str(c) for c in r] for r in rows]
    widths = [max(len(r[i]) for r in cells) for i in range(len(header))]

    def line(r):
        return "  ".join(
            c.ljust(w) if i < left else c.rjust(w) for i, (c, w) in enumerate(zip(r, widths))
        )

    print(line(cells[0]))
    print("  ".join("-" * w for w in widths))
    for r in cells[1:]:
        print(line(r))


def quest_section(rows, run_count):
    by_quest = {}
    for r in rows:
        by_quest.setdefault(int(r["n"]), []).append(r)
    out, flags = [], []
    for n in sorted(by_quest):
        rs = by_quest[n]
        title = rs[0]["title"]
        game = [float(r["game_s"]) for r in rs]
        real = [float(r["real_s"]) for r in rs]
        deaths = [int(r["deaths"]) for r in rs]
        xp = [int(r["xp_total"]) for r in rs]
        kills = [int(r["kills"]) for r in rs]
        copper = [int(r["copper_gained"]) for r in rs]
        med = statistics.median(game)
        why = []
        if med > SLOW_MEDIAN_S:
            why.append(f"median game time {clock(med)} is over {clock(SLOW_MEDIAN_S)}")
        if max(deaths) > MAX_DEATHS:
            why.append(f"{max(deaths)} deaths in one run")
        if why:
            # Quests taken while another was open share its time and fights.
            shared = sorted({int(o) for r in rs for o in r.get("overlaps", "").split()})
            if shared:
                why.append("overlaps quest " + ", ".join(map(str, shared)) + " in its span")
            flags.append((n, title, why))
        out.append(
            [
                n,
                title,
                f"{len(rs)}/{run_count}",
                clock(med),
                clock(max(game)),
                clock(statistics.median(real)),
                f"{statistics.median(deaths):g}",
                max(deaths),
                f"{statistics.median(xp):g}",
                f"{statistics.median(kills):g}",
                f"{statistics.median(copper):g}",
                "FLAG" if why else "",
            ]
        )
    header = [
        "#", "quest", "runs", "game med", "game worst", "real med",
        "deaths med", "deaths max", "xp med", "kills med", "copper med", "",
    ]  # fmt: skip
    print("Per quest (game time = accept to hand-in; xp includes the reward; copper gained)")
    table(header, out, left=2)
    return flags


def _levels_format(runs):
    if any("level_mining" in r for r in runs):
        return (
            "levels A/S/D/Mi/Bs",
            (
                "level_attack",
                "level_strength",
                "level_defence",
                "level_mining",
                "level_blacksmithing",
            ),
        )
    if any("level_attack" in r for r in runs):
        return (
            "levels A/S/D",
            ("level_attack", "level_strength", "level_defence"),
        )
    return (
        "levels M/D/HS/TC",
        ("level_melee", "level_defence", "level_heroic_strike", "level_thunder_clap"),
    )


def _format_levels(r, keys):
    if all(k in r for k in keys):
        return "/".join(r[k] for k in keys)
    if "level_attack" in r:
        return "/".join(r.get(k, "-") for k in keys)
    return "/".join(
        r.get(k, "-")
        for k in ("level_melee", "level_defence", "level_heroic_strike", "level_thunder_clap")
    )


def run_section(runs):
    levels_header, level_keys = _levels_format(runs)
    out = []
    for r in runs:
        out.append(
            [
                r["run"],
                r.get("kit") or "-",
                "yes" if r["completed"] == "1" else "NO",
                r["speed"] + "x",
                clock(float(r["game_s"])),
                clock(float(r["real_s"])),
                r["quests_done"],
                r["deaths"],
                r["xp_per_game_hour"],
                r["deaths_per_game_hour"],
                _format_levels(r, level_keys),
                r["copper_end"],
                r["repair_copper"],
            ]
        )  # fmt: skip
    header = [
        "run", "kit", "done", "speed", "game", "real", "quests", "deaths",
        "xp/game h", "deaths/game h", levels_header, "copper end", "repair c",
    ]  # fmt: skip
    print("Per run")
    table(header, out)
    if len(runs) > 1:
        def med(key):
            return statistics.median(float(r[key]) for r in runs)

        print(
            f"\nMedian run: {clock(med('game_s'))} game, {med('deaths'):g} deaths, "
            f"{med('xp_per_game_hour'):g} xp/game h, {med('deaths_per_game_hour'):g} deaths/game h, "
            f"{med('copper_end'):g} copper left, {med('repair_copper'):g} spent on repairs"
        )


FLAG_PCT = 15.0  # a kit this far (percent) from the baseline kit on a headline number is flagged


def fnum(r, key, default=0.0):
    try:
        return float(r[key])
    except (KeyError, ValueError, TypeError):
        return default


def kit_of(r):
    return r.get("kit") or "warrior"


def kits_in(runs):
    """The kits the runs played, `warrior` first when there is one, else in the order met."""
    seen = []
    for r in runs:
        k = kit_of(r)
        if k not in seen:
            seen.append(k)
    return sorted(seen, key=lambda k: (k != "warrior", seen.index(k)))


def pct(a, b):
    """How far `a` is from the baseline `b`, in percent; None when there is no baseline."""
    if b == 0:
        return None if a == 0 else float("inf")
    return (a - b) / b * 100.0


def fmt_pct(p):
    if p is None:
        return "="
    if p == float("inf"):
        return "+inf"
    return f"{p:+.0f}%"


def read_kill_times(folder, schedule):
    """`bot: kill "name" level N in S s as KIT [(low_hp H%, min_res R)]` lines of each run's log."""
    kills = []
    kit_by_run = {r["run"]: r.get("kit") or "warrior" for r in schedule}
    pat = re.compile(
        r'bot: kill "(.*?)" level (\d+) in ([\d.]+)s as (\w+)'
        r'(?: \(low_hp (\d+)%, min_res (\d+)\))?'
    )
    for log in sorted(folder.glob("run-*.log")):
        m = re.fullmatch(r"run-(\d+)(?:\.err)?\.log", log.name)
        if not m:
            continue
        for line in log.read_text(encoding="utf-8", errors="replace").splitlines():
            k = pat.search(line)
            if k:
                low_hp = int(k.group(5)) if k.group(5) is not None else None
                min_res = int(k.group(6)) if k.group(6) is not None else None
                kills.append(
                    (
                        k.group(4),
                        k.group(1),
                        int(k.group(2)),
                        float(k.group(3)),
                        kit_by_run.get(m.group(1)),
                        low_hp,
                        min_res,
                    )
                )
    return kills


def read_log_counters(folder, schedule):
    """Counts `bot: rests` and `bot: payoff <ability> as <kit>` per run from the logs."""
    kit_by_run = {r["run"]: r.get("kit") or "warrior" for r in schedule}
    by_run = {}
    payoff_pat = re.compile(r"bot: payoff (\w+) as (\w+)")
    for log in sorted(folder.glob("run-*.log")):
        m = re.fullmatch(r"run-(\d+)(?:\.err)?\.log", log.name)
        if not m:
            continue
        rid = m.group(1)
        entry = by_run.setdefault(rid, {"kit": kit_by_run.get(rid, "warrior"), "rests": 0, "payoffs": {}})
        for line in log.read_text(encoding="utf-8", errors="replace").splitlines():
            if "bot: rests" in line:
                entry["rests"] += 1
            p = payoff_pat.search(line)
            if p:
                entry["payoffs"][p.group(1)] = entry["payoffs"].get(p.group(1), 0) + 1
    return by_run


def kit_section(folder, quests, runs):
    """Compares the kits the runs played with the first one (warrior). Returns flags."""
    kits = kits_in(runs)
    flags = []
    by_kit = {k: [r for r in runs if kit_of(r) == k] for k in kits}
    lands_keys = [h for h in runs[0] if h.startswith("lands_")]

    def med(k, key):
        return statistics.median(fnum(r, key) for r in by_kit[k])

    print("\nBy kit (median over its runs; the run clock stops when the chain is done)")
    out = []
    for k in kits:
        fight = med(k, "fight_s")
        out.append(
            [
                k,
                len(by_kit[k]),
                clock(med(k, "game_s")),
                f"{med(k, 'deaths'):g}",
                f"{sum(int(fnum(r, 'deaths')) for r in by_kit[k])}",
                f"{med(k, 'kills'):g}",
                f"{med(k, 'damage_per_min'):.0f}",
                f"{med(k, 'xp_per_game_hour'):.0f}",
                f"{med(k, 'kit_swaps'):g}",
                clock(med(k, "off_kit_s")),
                clock(fight),
                f"{med(k, 'starved_s'):.0f} ({med(k, 'starved_s') / fight * 100:.0f}%)" if fight else "-",
                f"{med(k, 'idle_s'):.0f} ({med(k, 'idle_s') / fight * 100:.0f}%)" if fight else "-",
            ]
        )
    header = [
        "kit", "runs", "chain med", "deaths med", "deaths all", "kills med", "dmg/min", "xp/game h",
        "swaps", "off-kit", "fight", "starved s", "idle s",
    ]  # fmt: skip
    table(header, out)
    print("  (fight = time in reach of a foe in the run's kit; starved = an ability held for lack of "
          "the resource; idle = nothing worth pressing; off-kit = time spent in the other kit for a "
          "`use` objective)")

    if lands_keys:
        print("\nAbility lands (median per run)")
        out = [[k] + [f"{med(k, h):g}" for h in lands_keys] for k in kits]
        table(["kit"] + [h[len("lands_"):] for h in lands_keys], out)

    if len(kits) > 1:
        base = kits[0]
        stamp_kit = {r["run"]: kit_of(r) for r in runs}
        print(f"\nAgainst {base} (flags are over {FLAG_PCT:.0f}% apart)")
        out = []
        for k in kits[1:]:
            for name, key in [
                ("chain game s", "game_s"), ("deaths", "deaths"), ("kills", "kills"),
                ("damage/min", "damage_per_min"), ("xp/game h", "xp_per_game_hour"),
            ]:  # fmt: skip
                a, b = med(k, key), med(base, key)
                p = pct(a, b)
                off = p is not None and abs(p) > FLAG_PCT
                if off:
                    flags.append(f"{k} {name}: {a:g} vs {base} {b:g} ({fmt_pct(p)})")
                out.append([k, name, f"{b:g}", f"{a:g}", fmt_pct(p), "FLAG" if off else ""])
        table(["kit", "metric", base, "kit", "diff", ""], out, left=2)

        # Per quest: the median game time of each kit.
        per = {}
        for r in quests:
            kit = stamp_kit.get(r["run"])
            if kit:
                per.setdefault((int(r["n"]), r["title"]), {}).setdefault(kit, []).append(float(r["game_s"]))
        out = []
        for (n, title), d in sorted(per.items()):
            if base not in d:
                continue
            b = statistics.median(d[base])
            row = [n, title, clock(b)]
            for k in kits[1:]:
                if k in d:
                    a = statistics.median(d[k])
                    p = pct(a, b)
                    off = p is not None and abs(p) > FLAG_PCT
                    if off:
                        flags.append(f"quest {n} {title!r}: {k} {clock(a)} vs {base} {clock(b)} ({fmt_pct(p)})")
                    row += [clock(a), fmt_pct(p) + (" FLAG" if off else "")]
                else:
                    row += ["-", ""]
            out.append(row)
        print("\nPer quest, median game time (accept to hand-in)")
        table(["#", "quest", base] + [x for k in kits[1:] for x in (k, "diff")], out, left=2)

    sched = read_schedule(folder)
    kills = read_kill_times(folder, sched)
    counters = read_log_counters(folder, sched)
    if kills:
        per = {}
        low_hps = {}
        min_ress = {}
        for kit, name, level, secs, run_kit, low_hp, min_res in kills:
            if run_kit and kit != run_kit:
                continue
            per.setdefault((name, level), {}).setdefault(kit, []).append(secs)
            if low_hp is not None:
                low_hps.setdefault(kit, []).append(low_hp)
            if min_res is not None:
                min_ress.setdefault(kit, []).append(min_res)
        if low_hps or counters:
            print("\nChallenge & payoffs (from the logs)")
            c_out = []
            for k in kits:
                k_runs = [v for v in counters.values() if v["kit"] == k]
                rests_med = f"{statistics.median(v['rests'] for v in k_runs):g}" if k_runs else "-"
                hs_pay = f"{statistics.median(v['payoffs'].get('heroic_strike', 0) for v in k_runs):g}" if k_runs else "-"
                ss_pay = f"{statistics.median(v['payoffs'].get('sinister_strike', 0) for v in k_runs):g}" if k_runs else "-"
                ev_pay = f"{statistics.median(v['payoffs'].get('eviscerate', 0) for v in k_runs):g}" if k_runs else "-"
                lhp = f"{statistics.median(low_hps[k]):.0f}%" if k in low_hps else "-"
                mres = f"{statistics.median(min_ress[k]):.0f} (min {min(min_ress[k])})" if k in min_ress else "-"
                c_out.append([k, lhp, rests_med, hs_pay, ss_pay, ev_pay, mres])
            table(["kit", "low hp med", "rests med", "hs payoff", "ss payoff", "ev payoff", "fight min res"], c_out)
        print("\nKill time per mob (game s from first in reach to death, from the logs)")
        out = []
        base = kits[0]
        for (name, level), d in sorted(per.items(), key=lambda x: (x[0][1], x[0][0])):
            row = [f"{name} {level}"]
            b = statistics.median(d[base]) if base in d else None
            for k in kits:
                row.append(f"{statistics.median(d[k]):.1f} (n={len(d[k])})" if k in d else "-")
            if len(kits) > 1 and b:
                for k in kits[1:]:
                    if k in d:
                        p = pct(statistics.median(d[k]), b)
                        off = p is not None and abs(p) > FLAG_PCT and len(d[k]) >= 3 and len(d[base]) >= 3
                        row.append(fmt_pct(p) + (" FLAG" if off else ""))
                        if off:
                            flags.append(
                                f"kill time {name} {level}: {k} {statistics.median(d[k]):.1f}s vs "
                                f"{base} {b:.1f}s ({fmt_pct(p)})"
                            )
                    else:
                        row.append("-")
            out.append(row)
        table(["mob"] + kits + [f"{k} diff" for k in kits[1:]], out)
    return flags


def read_schedule(folder):
    path = folder / "schedule.csv"
    if not path.exists():
        return []
    with path.open(newline="", encoding="utf-8") as f:
        return [r for r in csv.DictReader(f) if r.get("run")]


def overlap_s(a, b):
    return max(0.0, min(a["end"], b["end"]) - max(a["start"], b["start"]))


def schedule_section(folder, runs):
    """Wall clock of the batch and, per run, how many others ran alongside it. Returns flags."""
    sched = read_schedule(folder)
    if not sched:
        return []
    for r in sched:
        r["start"], r["end"] = float(r["start_unix"]), float(r["end_unix"])
    t0 = min(r["start"] for r in sched)
    by_stamp = {r["run"]: r for r in runs}
    out, ratios, flags = [], {}, []
    for r in sorted(sched, key=lambda r: r["start"]):
        wall = r["end"] - r["start"]
        others = sum(overlap_s(r, o) for o in sched if o is not r)
        run = by_stamp.get(r["stamp"])
        ratio = ""
        if run is not None and float(run["game_s"]) > 0:
            # Real seconds per game second, in units of 1/speed: 1.0 is the game keeping pace with
            # its speed setting; more means frames were slower than the speed asked for.
            ratio_v = float(run["real_s"]) * float(run["speed"]) / float(run["game_s"])
            ratios[r["run"]] = ratio_v
            ratio = f"{ratio_v:.2f}"
        out.append(
            [
                r["run"],
                r["seed"],
                clock(r["start"] - t0),
                clock(r["end"] - t0),
                clock(wall),
                f"{others / wall:.1f}" if wall > 0 else "0.0",
                ratio,
                f"{int(r['hitch_ms']) / 1000:.0f}" if int(r["hitch_ms"]) else "",
                "" if r["verdict"] == "ok" else "INVALID",
            ]
        )
    wall_total = max(r["end"] for r in sched) - t0
    busy = sum(r["end"] - r["start"] for r in sched)
    print(
        f"\nWall clock: {len(sched)} run(s) in {clock(wall_total)} "
        f"({busy / wall_total:.1f} runs in flight on average, {clock(busy)} of play)"
    )
    header = ["run", "seed", "start", "end", "wall", "others alongside", "real/game x speed", "hitch s", ""]
    table(header, out, left=0)
    if len(ratios) > 1:
        lo, hi = min(ratios.values()), max(ratios.values())
        if hi > 1.25 * lo:
            flags.append(
                f"real time per game second varies {lo:.2f}x to {hi:.2f}x between runs: the "
                "slower ones shared the machine with more runs, so their frames (and combat steps) "
                "were coarser; compare their quest times with a run that had it to itself"
            )
    for r in sched:
        if int(r["hitch_ms"]) > 30000:
            flags.append(
                f"run {r['run']}: one frame blocked {int(r['hitch_ms']) / 1000:.0f} s (something "
                "else held the machine); its real-second columns are inflated"
            )
    return flags


def main(argv):
    if len(argv) != 2:
        print(__doc__)
        return 2
    folder = Path(argv[1])
    quests = read_rows(folder, "quests")
    runs = read_rows(folder, "run")
    if not runs:
        print(f"no *-run.csv files in {folder}")
        return 2
    print(f"Balance report: {folder} ({len(runs)} run(s))\n")
    kits = kits_in(runs)
    flags = []
    if len(kits) > 1:
        stamp_kit = {r["run"]: kit_of(r) for r in runs}
        for k in kits:
            n = sum(1 for r in runs if kit_of(r) == k)
            print(f"== {k} ==")
            for n_, title_, why_ in quest_section(
                [q for q in quests if stamp_kit.get(q["run"]) == k], n
            ):
                flags.append((n_, f"[{k}] {title_}", why_))
            print()
    else:
        flags = quest_section(quests, len(runs))
        print()
    run_section(runs)
    kit_flags = kit_section(folder, quests, runs) if any(r.get("kit") for r in runs) else []
    cut = [r["run"] for r in runs if r["completed"] != "1"]
    # Game time steps at most a quarter second a frame, so a stalled process stretches real time
    # alone: real seconds far past game seconds / speed mean a stall, not slow play.
    stalled = [
        (r["run"], float(r["real_s"]) - float(r["game_s"]) / float(r["speed"]))
        for r in runs
        if float(r["real_s"]) > STALL_RATIO * float(r["game_s"]) / float(r["speed"])
    ]
    sched_flags = schedule_section(folder, runs)
    print("\nFlags")
    for f in sched_flags:
        print(f"  {f}")
    if cut:
        print(f"  run(s) cut off before every quest was done: {', '.join(cut)}")
    for run, extra in stalled:
        print(
            f"  run {run}: real time is {clock(extra)} past what its game time and speed predict; "
            "the process stalled, so its real seconds (and the real column of any quest it stalled inside) "
            "are inflated; game seconds are fine"
        )
    for n, title, why in flags:
        print(f"  quest {n} {title!r}: {'; '.join(why)}")
    for f in kit_flags:
        print(f"  kit: {f}")
    if not flags and not cut and not stalled and not sched_flags and not kit_flags:
        print("  none")
    overlapping = sorted({int(r["n"]) for r in quests if r.get("overlaps")})
    if overlapping:
        print(
            "\nNote: quests "
            + ", ".join(map(str, overlapping))
            + " were taken while another was open in at least one run, so their columns also hold"
            " what happened for the other."
        )
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
