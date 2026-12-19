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
        "run", "done", "speed", "game", "real", "quests", "deaths",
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
    flags = quest_section(quests, len(runs))
    print()
    run_section(runs)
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
    if not flags and not cut and not stalled and not sched_flags:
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
