# Plays Hearthmoor's Northshire chain N times with the quest bot and writes each run's balance CSVs
# (HEARTHMOOR_BALANCE, see crates/hearthmoor-game/src/devrun.rs) into one folder, then prints the
# report.
#
#   scripts/balance-run.ps1 -Runs 5                  # five runs at 4x game speed, three at a time
#   scripts/balance-run.ps1 -Runs 3 -Speed 8         # faster, coarser frames
#   scripts/balance-run.ps1 -Runs 5 -Parallel 1      # one after another, no overlap
#   scripts/balance-run.ps1 -Runs 5 -Seed 100        # run i is seeded 100 + i
#   scripts/balance-run.ps1 -Runs 5 -Profile play    # the release-like `play` build
#   scripts/balance-run.ps1 -Runs 5 -NoBuild         # play the binary that is already built
#   scripts/balance-run.ps1 -Runs 3 -Kit warrior,rogue   # 3 runs of each kit, same seeds, one folder
#
# Builds once, then plays the runs, up to -Parallel at a time. Each run gets its own scratch
# BENILLA_HOME, so your real save is never touched, its own seed (HEARTHMOOR_SEED: -Seed plus the
# run's number) and its own log. Everything lands in target/balance/<UTC stamp>/:
# <run-stamp>-quests.csv and <run-stamp>-run.csv per run, run-<n>.log, schedule.csv (each run's
# real start and end, seed and verdict, which the report uses to say when runs slowed each other)
# and scratch/run-<n>/ (the throwaway save). A seed fixes the game's random rolls, not its frame
# timing, so a seeded run is similar to another with that seed, never identical.
#
# A run is checked from its log before it counts: the world loaded (the balance clock started),
# every quest handed in, "every quest is done", and both CSVs written with completed=1. A run that
# fails the check is listed and left out of the exit code's success.
param(
    [Parameter(Mandatory = $true)][ValidateRange(1, 100)][int]$Runs,
    # Game time multiplier (HEARTHMOOR_SPEED, 0.1 - 16). Higher is quicker but steps combat in
    # coarser frames, so the numbers drift from the 1x game; see docs/HEARTHMOOR.md.
    [double]$Speed = 4,
    # Games running at once. Each is a full client, so more than three or four starve each other
    # of CPU/GPU and the frames (and the combat steps) get coarser; schedule.csv shows when.
    [ValidateRange(1, 16)][int]$Parallel = 3,
    # Base seed: run i plays HEARTHMOOR_SEED = Seed + i. Default: from the clock, printed.
    [uint32]$Seed = 0,
    # Cargo profile to build and run: dev (target/debug) or play (target/play).
    [ValidateSet('dev', 'play')][string]$Profile = 'dev',
    # Real seconds one run may take before the bot stops it (HEARTHMOOR_MAX_S).
    [int]$MaxSeconds = 1500,
    # Skip the build and play the exe already there (the tree may hold edits you do not want in).
    [switch]$NoBuild,
    # The kit(s) the hero plays (HEARTHMOOR_KIT): -Runs runs of each, in the order given, run i of
    # every kit with the same seed, so the kits are compared on the same rolls.
    [ValidateSet('warrior', 'rogue')][string[]]$Kit = @('warrior')
)
$ErrorActionPreference = 'Stop'

$root = Split-Path -Parent $PSScriptRoot
Set-Location $root

# Cargo reports progress on stderr, which Windows PowerShell 5.1 turns into a terminating error
# under 'Stop' when its output is redirected; judge the build by its exit code instead.
$ErrorActionPreference = 'Continue'
$built = 0
if ($Profile -eq 'play') {
    if (-not $NoBuild) { cargo build --profile play -p hearthmoor; $built = $LASTEXITCODE }
    $exe = Join-Path $root 'target\play\hearthmoor.exe'
}
else {
    if (-not $NoBuild) { cargo build -p hearthmoor; $built = $LASTEXITCODE }
    $exe = Join-Path $root 'target\debug\hearthmoor.exe'
}
$ErrorActionPreference = 'Stop'
if ($built -ne 0) { throw "cargo build failed ($built)" }
if (-not (Test-Path $exe)) { throw "no $exe after the build" }

if ($Seed -eq 0) { $Seed = [uint32]([DateTimeOffset]::UtcNow.ToUnixTimeSeconds() % 1000000) * 100 }
$Parallel = [Math]::Min($Parallel, $Runs * $Kit.Count)
$AllRuns = $Runs * $Kit.Count

$stamp = (Get-Date).ToUniversalTime().ToString('yyyyMMdd-HHmmss')
$folder = Join-Path $root "target\balance\$stamp"
New-Item -ItemType Directory -Force $folder | Out-Null
Write-Host "balance: $AllRuns run(s) ($Runs of each of: $($Kit -join ', ')) at ${Speed}x, $Parallel at a time, seeds $($Seed + 1)..$($Seed + $Runs), writing to $folder"

# What this shell had before, restored at the end.
$keys = 'WOW_UNATTENDED', 'WOW_NOSOUND', 'HEARTHMOOR_AUTOQUEST', 'HEARTHMOOR_EXIT_WHEN_DONE',
'HEARTHMOOR_SPEED', 'HEARTHMOOR_MAX_S', 'HEARTHMOOR_BALANCE', 'HEARTHMOOR_SEED', 'BENILLA_HOME', 'HEARTHMOOR_KIT'
$saved = @{}
foreach ($k in $keys) { $saved[$k] = [Environment]::GetEnvironmentVariable($k) }

function Get-UnixNow { [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds() / 1000.0 }

$schedule = Join-Path $folder 'schedule.csv'
'run,seed,speed,stamp,start_unix,end_unix,hitch_ms,verdict,kit' | Set-Content $schedule -Encoding ascii

# Judges a finished run from its log and files; returns the stamp, the worst frame hitch and the
# list of problems.
function Test-Run($job) {
    $text = (Get-Content $job.log, $job.err -ErrorAction SilentlyContinue) -join "`n"
    $problems = @()
    if ($job.proc.ExitCode -ne 0) { $problems += "exit code $($job.proc.ExitCode)" }
    $runStamp = ''
    if ($text -match 'balance: run (\S+) clock started') { $runStamp = $Matches[1] }
    else { $problems += 'the world never loaded (no clock start)' }
    $handed = ([regex]::Matches($text, 'balance: quest \d+ ')).Count
    if ($handed -lt 1) { $problems += 'no quest handed in' }
    if ($text -notmatch 'bot: every quest is done') { $problems += 'no "every quest is done"' }
    # The hero must have played the kit this run asked for.
    if ($text -notmatch "hearthmoor: hero kit $($job.kit) ") { $problems += "the hero never played the $($job.kit) kit" }
    if ($runStamp) {
        $file = Join-Path $folder "$runStamp-run.csv"
        $row = $null
        if (Test-Path $file) { $row = Import-Csv $file }
        if (-not $row) { $problems += 'no run csv' }
        elseif ($row.completed -ne '1') { $problems += 'run csv says completed=0 (cut off)' }
    }
    # A frame the process sat blocked for (a busy disk, a sleeping display, another build) stretches
    # the real seconds but not the game seconds, beyond what the clock's step cap allows.
    $hitch = 0
    foreach ($m in [regex]::Matches($text, 'frame hitch: (\d+) ms')) { $hitch = [Math]::Max($hitch, [int64]$m.Groups[1].Value) }
    [pscustomobject]@{ stamp = $runStamp; handed = $handed; hitch = $hitch; problems = $problems }
}

$failed = @()
$active = @()
$next = 1
$done = 0
$total = [Diagnostics.Stopwatch]::StartNew()
try {
    while ($next -le $AllRuns -or $active.Count -gt 0) {
        while ($next -le $AllRuns -and $active.Count -lt $Parallel) {
            $i = $next
            $next++
            $kitName = $Kit[[Math]::Floor(($i - 1) / $Runs)]
            $seedIndex = (($i - 1) % $Runs) + 1
            $home_ = Join-Path $folder "scratch\run-$i"
            New-Item -ItemType Directory -Force $home_ | Out-Null
            $job = [pscustomobject]@{
                i    = $i
                kit  = $kitName
                seed = $Seed + $seedIndex
                log  = Join-Path $folder "run-$i.log"
                err  = Join-Path $folder "run-$i.err.log"
                proc = $null
                t0   = 0.0
            }
            $env:WOW_UNATTENDED = '1'
            $env:WOW_NOSOUND = '1'
            $env:HEARTHMOOR_AUTOQUEST = '1'
            $env:HEARTHMOOR_EXIT_WHEN_DONE = '1'
            $env:HEARTHMOOR_SPEED = "$Speed"
            $env:HEARTHMOOR_MAX_S = "$MaxSeconds"
            $env:HEARTHMOOR_BALANCE = $folder
            $env:HEARTHMOOR_SEED = "$($job.seed)"
            $env:HEARTHMOOR_KIT = $job.kit
            $env:BENILLA_HOME = $home_
            $job.t0 = Get-UnixNow
            $job.proc = Start-Process -FilePath $exe -WorkingDirectory $root -NoNewWindow -PassThru `
                -RedirectStandardOutput $job.log -RedirectStandardError $job.err
            $null = $job.proc.Handle # keeps the exit code readable after the process ends
            $active += $job
            Write-Host ("run {0}/{1}: started ({4}, seed {2}, {3} running)" -f $i, $AllRuns, $job.seed, $active.Count, $job.kit)
        }
        Start-Sleep -Seconds 2
        foreach ($job in @($active | Where-Object { $_.proc.HasExited })) {
            $t1 = Get-UnixNow
            $active = @($active | Where-Object { $_.i -ne $job.i })
            $done++
            $r = Test-Run $job
            $note = ''
            if ($r.hitch -gt 30000) { $note = (" (note: one frame blocked {0:N0} s, so its real-second columns are inflated)" -f ($r.hitch / 1000)) }
            $verdict = 'ok'
            if ($r.problems.Count -gt 0) { $verdict = ($r.problems -join '; ') -replace ',', ' ' }
            ('{0},{1},{2},{3},{4:F3},{5:F3},{6},{7},{8}' -f $job.i, $job.seed, $Speed, $r.stamp, $job.t0, $t1, $r.hitch, $verdict, $job.kit) |
                Add-Content $schedule -Encoding ascii
            if ($r.problems.Count -eq 0) {
                Write-Host ("run {0}/{1}: ok ({6}), {2} quests handed in, {3:N0} real s{4} ({5} of {1} finished)" -f $job.i, $AllRuns, $r.handed, ($t1 - $job.t0), $note, $done, $job.kit)
            }
            else {
                $failed += $job.i
                Write-Host ("run {0}/{1}: INVALID ({2}) - see {3}" -f $job.i, $AllRuns, ($r.problems -join '; '), $job.log)
            }
        }
    }
}
finally {
    foreach ($job in $active) { if (-not $job.proc.HasExited) { Stop-Process -Id $job.proc.Id -Force -ErrorAction SilentlyContinue } }
    foreach ($k in $keys) { [Environment]::SetEnvironmentVariable($k, $saved[$k]) }
}
Write-Host ("balance: {0} run(s) in {1:N1} min wall clock, {2} at a time, {3} invalid" -f $AllRuns, $total.Elapsed.TotalMinutes, $Parallel, $failed.Count)

$report = Join-Path $PSScriptRoot 'balance-report.py'
python -I $report $folder
if ($failed.Count -gt 0) { exit 1 }
