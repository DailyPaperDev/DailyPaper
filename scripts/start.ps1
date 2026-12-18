param([switch]$NoBrowser)

$ErrorActionPreference = "Stop"
$port = 8765
$baseUrl = "http://127.0.0.1:$port/"
$projectDir = Split-Path -Parent $PSScriptRoot
$runtimeDir = Join-Path $projectDir "runtime"
$logDir = Join-Path $runtimeDir "logs"

$uvExe = Join-Path $env:USERPROFILE ".local\bin\uv.exe"
if (-not (Test-Path -LiteralPath $uvExe)) {
    $cmd = Get-Command uv -ErrorAction SilentlyContinue
    if ($cmd) { $uvExe = $cmd.Source }
    else { throw "uv is required. Install uv and run: uv sync" }
}

$healthy = $false
try {
    $health = Invoke-RestMethod -Uri ($baseUrl + "api/health") -TimeoutSec 1
    if ($health.ok) { $healthy = $true }
} catch {}

if (-not $healthy) {
    New-Item -ItemType Directory -Force -Path $logDir | Out-Null
    & $uvExe sync --project $projectDir --quiet
    if ($LASTEXITCODE -ne 0) { throw "uv sync failed. See pyproject.toml and uv.lock." }
    $pythonExe = Join-Path $projectDir ".venv\Scripts\python.exe"
    if (-not (Test-Path -LiteralPath $pythonExe)) { throw "uv environment is missing .venv/Scripts/python.exe." }
    $process = Start-Process -FilePath $pythonExe -ArgumentList @("-m", "dailypaper", "serve", "--port", "$port") -WorkingDirectory $projectDir -WindowStyle Hidden -PassThru -RedirectStandardOutput (Join-Path $logDir "server.out.log") -RedirectStandardError (Join-Path $logDir "server.err.log")
    for ($i = 0; $i -lt 60; $i++) {
        Start-Sleep -Milliseconds 250
        try {
            $health = Invoke-RestMethod -Uri ($baseUrl + "api/health") -TimeoutSec 1
            if ($health.ok) { $healthy = $true; break }
        } catch {}
    }
    if ($healthy) {
        $listener = Get-NetTCPConnection -LocalPort $port -State Listen -ErrorAction SilentlyContinue | Select-Object -First 1
        if ($listener) {
            Set-Content -LiteralPath (Join-Path $runtimeDir "server.pid") -Value $listener.OwningProcess -Encoding ascii
        }
    }
}

if (-not $healthy) { throw "DailyPaper server failed to start. See runtime/logs/server.err.log." }
if (-not $NoBrowser) { Start-Process $baseUrl }
Write-Output ("DailyPaper is running: " + $baseUrl)
Write-Output ("Database: " + (Join-Path $runtimeDir "radar.db"))
