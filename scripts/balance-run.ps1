# Plays Hearthmoor's Northshire chain N times with the quest bot and writes each run's balance CSVs
# (HEARTHMOOR_BALANCE, see crates/hearthmoor-game/src/devrun.rs) into one folder, then prints the
# report.
#
#   scripts/balance-run.ps1 -Runs 5                  # five runs at 4x game speed
#   scripts/balance-run.ps1 -Runs 3 -Speed 8         # faster, coarser frames
#   scripts/balance-run.ps1 -Runs 5 -Profile play    # the release-like `play` build
#   scripts/balance-run.ps1 -Runs 5 -NoBuild         # play the binary that is already built
#
# Builds once, then plays the runs one after another. Each run gets its own scratch BENILLA_HOME,
# so your real save is never touched, and its own log. Everything lands in
# target/balance/<UTC stamp>/: <run-stamp>-quests.csv and <run-stamp>-run.csv per run,
# run-<n>.log, and scratch/run-<n>/ (the throwaway save). The game's random rolls are seeded from
# the clock, and HEARTHMOOR_SEED does not exist: seeding needs a change to rng.rs.
#
# A run is checked from its log before it counts: the world loaded (the balance clock started),
# every quest handed in, "every quest is done", and both CSVs written with completed=1. A run that
# fails the check is listed and left out of the exit code's success.
param(
    [Parameter(Mandatory = $true)][ValidateRange(1, 100)][int]$Runs,
    # Game time multiplier (HEARTHMOOR_SPEED, 0.1 - 8). Higher is quicker but steps combat in
    # coarser frames, so the numbers are a little off the 1x game.
    [double]$Speed = 4,
    # Cargo profile to build and run: dev (target/debug) or play (target/play).
    [ValidateSet('dev', 'play')][string]$Profile = 'dev',
    # Real seconds one run may take before the bot stops it (HEARTHMOOR_MAX_S).
    [int]$MaxSeconds = 1500,
    # Skip the build and play the exe already there (the tree may hold edits you do not want in).
    [switch]$NoBuild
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

$stamp = (Get-Date).ToUniversalTime().ToString('yyyyMMdd-HHmmss')
$folder = Join-Path $root "target\balance\$stamp"
New-Item -ItemType Directory -Force $folder | Out-Null
Write-Host "balance: $Runs run(s) at ${Speed}x, writing to $folder"

# What this shell had before, restored at the end.
$keys = 'WOW_UNATTENDED', 'WOW_NOSOUND', 'HEARTHMOOR_AUTOQUEST', 'HEARTHMOOR_EXIT_WHEN_DONE',
'HEARTHMOOR_SPEED', 'HEARTHMOOR_MAX_S', 'HEARTHMOOR_BALANCE', 'BENILLA_HOME'
$saved = @{}
foreach ($k in $keys) { $saved[$k] = [Environment]::GetEnvironmentVariable($k) }

$failed = @()
$total = [Diagnostics.Stopwatch]::StartNew()
try {
    for ($i = 1; $i -le $Runs; $i++) {
        $home_ = Join-Path $folder "scratch\run-$i"
        New-Item -ItemType Directory -Force $home_ | Out-Null
        $log = Join-Path $folder "run-$i.log"
        $err = Join-Path $folder "run-$i.err.log"
        $env:WOW_UNATTENDED = '1'
        $env:WOW_NOSOUND = '1'
        $env:HEARTHMOOR_AUTOQUEST = '1'
        $env:HEARTHMOOR_EXIT_WHEN_DONE = '1'
        $env:HEARTHMOOR_SPEED = "$Speed"
        $env:HEARTHMOOR_MAX_S = "$MaxSeconds"
        $env:HEARTHMOOR_BALANCE = $folder
        $env:BENILLA_HOME = $home_

        $before = @(Get-ChildItem $folder -Filter '*-run.csv' -ErrorAction SilentlyContinue).Count
        $clock = [Diagnostics.Stopwatch]::StartNew()
        $p = Start-Process -FilePath $exe -WorkingDirectory $root -NoNewWindow -PassThru -Wait `
            -RedirectStandardOutput $log -RedirectStandardError $err
        $clock.Stop()

        # The run's proof, from its log and its files.
        $text = (Get-Content $log, $err -ErrorAction SilentlyContinue) -join "`n"
        $problems = @()
        if ($p.ExitCode -ne 0) { $problems += "exit code $($p.ExitCode)" }
        if ($text -notmatch 'balance: run \S+ clock started') { $problems += 'the world never loaded (no clock start)' }
        $handed = ([regex]::Matches($text, 'balance: quest \d+ ')).Count
        if ($handed -lt 1) { $problems += 'no quest handed in' }
        if ($text -notmatch 'bot: every quest is done') { $problems += 'no "every quest is done"' }
        $csv = @(Get-ChildItem $folder -Filter '*-run.csv' | Sort-Object Name | Select-Object -Skip $before)
        if ($csv.Count -ne 1) { $problems += "expected one new run csv, found $($csv.Count)" }
        else {
            $row = Import-Csv $csv[0].FullName
            if ($row.completed -ne '1') { $problems += 'run csv says completed=0 (cut off)' }
        }
        # A frame the process sat blocked for (a busy disk, a sleeping display) stretches the real
        # seconds but not the game seconds: the game's clock steps at most a quarter second a frame.
        $hitch = 0
        foreach ($m in [regex]::Matches($text, 'frame hitch: (\d+) ms')) { $hitch = [Math]::Max($hitch, [int64]$m.Groups[1].Value) }
        $note = ''
        if ($hitch -gt 30000) { $note = (" (note: one frame blocked {0:N0} s, so its real-second columns are inflated)" -f ($hitch / 1000)) }
        if ($problems.Count -eq 0) {
            Write-Host ("run {0}/{1}: ok, {2} quests handed in, {3:N0} real s{4}" -f $i, $Runs, $handed, $clock.Elapsed.TotalSeconds, $note)
        }
        else {
            $failed += $i
            Write-Host ("run {0}/{1}: INVALID ({2}) - see {3}" -f $i, $Runs, ($problems -join '; '), $log)
        }
    }
}
finally {
    foreach ($k in $keys) { [Environment]::SetEnvironmentVariable($k, $saved[$k]) }
}
Write-Host ("balance: {0} run(s) in {1:N1} min, {2} invalid" -f $Runs, $total.Elapsed.TotalMinutes, $failed.Count)

$report = Join-Path $PSScriptRoot 'balance-report.py'
python -I $report $folder
if ($failed.Count -gt 0) { exit 1 }
