#!/usr/bin/env python3
"""Reads the balance CSVs Hearthmoor's quest bot writes (HEARTHMOOR_BALANCE) and prints a table per
quest and a summary per run, flagging what looks off.

    python scripts/balance-report.py target/balance/<stamp>

Reads every <stamp>-quests.csv and <stamp>-run.csv in the folder (standard library only). Flags a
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


def run_section(runs):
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
                "/".join(r[k] for k in (
                    "level_melee", "level_defence", "level_heroic_strike", "level_thunder_clap"
                )),
                r["copper_end"],
                r["repair_copper"],
            ]
        )  # fmt: skip
    header = [
        "run", "done", "speed", "game", "real", "quests", "deaths",
        "xp/game h", "deaths/game h", "levels M/D/HS/TC", "copper end", "repair c",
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
    print("\nFlags")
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
    if not flags and not cut and not stalled:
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
