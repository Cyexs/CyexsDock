# Measures CyexsDock's memory and CPU while it runs, and adds one row to docs\footprint.md.
# Counts the app and all its WebView2 processes (the watchdog copy is listed apart).
#   powershell -ExecutionPolicy Bypass -File scripts\measure.ps1 -Label "idle, notch closed" -Seconds 60
param(
    [Parameter(Mandatory = $true)][string]$Label,
    [int]$Seconds = 60
)
$ErrorActionPreference = "Stop"

$all = Get-CimInstance Win32_Process
$app = $all | Where-Object { $_.Name -eq "cyexs.exe" -and $_.CommandLine -notmatch "--watchdog" } | Select-Object -First 1
if (-not $app) { throw "CyexsDock is not running." }
$watchdog = $all | Where-Object { $_.Name -eq "cyexs.exe" -and $_.CommandLine -match "--watchdog" } | Select-Object -First 1

# The app and every process below it (WebView2 browser, renderers, GPU, utility).
$tree = [System.Collections.Generic.List[int]]::new()
$queue = [System.Collections.Generic.Queue[int]]::new()
$queue.Enqueue([int]$app.ProcessId)
while ($queue.Count) {
    $id = $queue.Dequeue()
    if ($tree.Contains($id)) { continue }
    $tree.Add($id)
    $all | Where-Object { $_.ParentProcessId -eq $id -and $_.ProcessId -ne $id } | ForEach-Object { $queue.Enqueue([int]$_.ProcessId) }
}

function Sample {
    $ws = 0; $priv = 0; $cpu = 0.0
    foreach ($id in $tree) {
        $p = Get-Process -Id $id -ErrorAction SilentlyContinue
        if (-not $p) { continue }
        $priv += $p.PrivateMemorySize64
        $cpu += $p.TotalProcessorTime.TotalSeconds
        $f = Get-CimInstance Win32_PerfFormattedData_PerfProc_Process -Filter "IDProcess=$id" -ErrorAction SilentlyContinue
        if ($f) { $ws += [int64]$f.WorkingSetPrivate }
    }
    [pscustomobject]@{ Ws = $ws; Priv = $priv; Cpu = $cpu }
}

$cores = [Environment]::ProcessorCount
$first = Sample
$samples = @()
$clock = [Diagnostics.Stopwatch]::StartNew()
while ($clock.Elapsed.TotalSeconds -lt $Seconds) {
    Start-Sleep -Seconds 1
    $samples += Sample
}
$last = $samples[-1]
$mb = 1MB
$avgWs = ($samples | Measure-Object Ws -Average).Average / $mb
$maxWs = ($samples | Measure-Object Ws -Maximum).Maximum / $mb
$avgPriv = ($samples | Measure-Object Priv -Average).Average / $mb
$cpuPct = ($last.Cpu - $first.Cpu) / ($clock.Elapsed.TotalSeconds * $cores) * 100
$version = (Get-Item $app.ExecutablePath).VersionInfo.ProductVersion
$wd = if ($watchdog) { [string]::Format([Globalization.CultureInfo]::InvariantCulture, "{0:F1}", ((Get-Process -Id $watchdog.ProcessId).PrivateMemorySize64 / $mb)) } else { "-" }

$file = Join-Path $PSScriptRoot "..\docs\footprint.md"
if (-not (Test-Path $file)) {
    @(
        "# Footprint measurements",
        "",
        "Measured with ``scripts\measure.ps1``: the app and all its WebView2 processes. TM memory = private working set (what Task Manager shows). Private bytes = committed memory. CPU = average over the run, as % of all logical CPUs. Watchdog = private bytes of the ``--watchdog`` copy.",
        "",
        "| Label | Date | Version | Processes | Seconds | Avg TM memory MB | Max TM memory MB | Avg private bytes MB | Avg CPU % | Watchdog MB |",
        "|---|---|---|---|---|---|---|---|---|---|"
    ) | Set-Content -Path $file -Encoding utf8
}
$row = [string]::Format([Globalization.CultureInfo]::InvariantCulture, "| {0} | {1:yyyy-MM-dd HH:mm} | {2} | {3} | {4} | {5:F1} | {6:F1} | {7:F1} | {8:F3} | {9} |", $Label, (Get-Date), $version, $tree.Count, [int]$clock.Elapsed.TotalSeconds, $avgWs, $maxWs, $avgPriv, $cpuPct, $wd
Add-Content -Path $file -Value $row -Encoding utf8
$row
