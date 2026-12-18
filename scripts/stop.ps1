$ErrorActionPreference = "SilentlyContinue"
$projectDir = Split-Path -Parent $PSScriptRoot
$dataDir = if ($env:DAILYPAPER_DATA_DIR) { $env:DAILYPAPER_DATA_DIR } else { Join-Path $projectDir "runtime" }
$stopped = @()

foreach ($item in @(@{ File = "server.pid"; Port = 8765 }, @{ File = "frontend.pid"; Port = 5173 })) {
    $pidFile = Join-Path $dataDir $item.File
    if (Test-Path -LiteralPath $pidFile) {
        $savedPid = [int](Get-Content -LiteralPath $pidFile -Raw).Trim()
        $process = Get-Process -Id $savedPid -ErrorAction SilentlyContinue
        if ($process -and $process.ProcessName -match "python|node") {
            Stop-Process -Id $savedPid -Force
            $stopped += $savedPid
        }
        Remove-Item -LiteralPath $pidFile -ErrorAction SilentlyContinue
    }
    $listeners = Get-NetTCPConnection -LocalPort $item.Port -State Listen -ErrorAction SilentlyContinue
    foreach ($listener in $listeners) {
        $listenerPid = [int]$listener.OwningProcess
        if ($stopped -contains $listenerPid) { continue }
        $process = Get-Process -Id $listenerPid -ErrorAction SilentlyContinue
        if ($process -and $process.ProcessName -match "python|node") {
            Stop-Process -Id $listenerPid -Force
            $stopped += $listenerPid
        }
    }
}

if ($stopped.Count -gt 0) {
    Write-Output ("Stopped DailyPaper processes (PID " + ($stopped -join ", ") + ").")
} else {
    Write-Output "No running DailyPaper processes found."
}
