$ErrorActionPreference = "SilentlyContinue"
$projectDir = Split-Path -Parent $PSScriptRoot
$runtimeDir = Join-Path $projectDir "runtime"
$pidFile = Join-Path $runtimeDir "server.pid"
$port = 8765
$stopped = @()

if (Test-Path -LiteralPath $pidFile) {
    $serverPid = [int](Get-Content -LiteralPath $pidFile -Raw).Trim()
    $process = Get-Process -Id $serverPid -ErrorAction SilentlyContinue
    if ($process -and $process.ProcessName -match "python") {
        Stop-Process -Id $serverPid -Force
        $stopped += $serverPid
    }
    Remove-Item -LiteralPath $pidFile -ErrorAction SilentlyContinue
}

$listeners = Get-NetTCPConnection -LocalPort $port -State Listen -ErrorAction SilentlyContinue
foreach ($listener in $listeners) {
    $listenerPid = [int]$listener.OwningProcess
    if ($stopped -contains $listenerPid) { continue }
    $process = Get-Process -Id $listenerPid -ErrorAction SilentlyContinue
    if ($process -and $process.ProcessName -match "python") {
        Stop-Process -Id $listenerPid -Force
        $stopped += $listenerPid
    }
}

if ($stopped.Count -gt 0) {
    Write-Output ("Stopped DailyPaper server (PID " + ($stopped -join ", ") + ").")
} else {
    Write-Output "No running DailyPaper server process found."
}
