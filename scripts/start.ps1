param([switch]$NoBrowser)

$ErrorActionPreference = "Stop"
$backendPort = 8765
$frontendPort = 5173
$projectDir = Split-Path -Parent $PSScriptRoot
$frontendDir = Join-Path $projectDir "frontend"
$dataDir = $env:DAILYPAPER_DATA_DIR
if (-not $dataDir) {
    $bootstrapPaths = Join-Path $projectDir "runtime\paths.json"
    if (Test-Path -LiteralPath $bootstrapPaths) {
        try {
            $bootstrap = Get-Content -LiteralPath $bootstrapPaths -Raw -Encoding UTF8 | ConvertFrom-Json
            if ($bootstrap.dataDir) { $dataDir = [string]$bootstrap.dataDir }
        } catch {}
    }
}
if (-not $dataDir) { $dataDir = Join-Path $projectDir "runtime" }
$env:DAILYPAPER_DATA_DIR = $dataDir
$logDir = Join-Path $dataDir "logs"
$backendUrl = "http://127.0.0.1:$backendPort/"
$frontendUrl = "http://127.0.0.1:$frontendPort/"

$uvExe = Join-Path $env:USERPROFILE ".local\bin\uv.exe"
if (-not (Test-Path -LiteralPath $uvExe)) {
    $cmd = Get-Command uv -ErrorAction SilentlyContinue
    if ($cmd) { $uvExe = $cmd.Source }
    else { throw "uv is required. Install uv and run: uv sync" }
}
$npmExe = (Get-Command npm.cmd -ErrorAction SilentlyContinue).Source
if (-not $npmExe) { throw "npm is required to run the Vue frontend." }

New-Item -ItemType Directory -Force -Path $logDir | Out-Null

# Unified path config (environment variables take precedence over data-dir/paths.json).
$pathsConfig = if ($env:DAILYPAPER_PATHS_CONFIG) { $env:DAILYPAPER_PATHS_CONFIG } else { Join-Path $dataDir "paths.json" }
if (-not $env:DAILYPAPER_PATHS_CONFIG) { $env:DAILYPAPER_PATHS_CONFIG = $pathsConfig }
if (Test-Path -LiteralPath $pathsConfig) {
    try {
        $pathCfg = Get-Content -LiteralPath $pathsConfig -Raw -Encoding UTF8 | ConvertFrom-Json
        if ($pathCfg.dbPath -and -not $env:DAILYPAPER_DB_PATH) { $env:DAILYPAPER_DB_PATH = $pathCfg.dbPath }
        if ($pathCfg.pdfDir -and -not $env:DAILYPAPER_PDF_DIR) { $env:DAILYPAPER_PDF_DIR = $pathCfg.pdfDir }
    } catch {
        Write-Warning ("Cannot read path config: " + $pathsConfig)
    }
}
$displayDb = if ($env:DAILYPAPER_DB_PATH) { $env:DAILYPAPER_DB_PATH } else { Join-Path $dataDir "radar.db" }

$backendHealthy = $false
try {
    $health = Invoke-RestMethod -Uri ($backendUrl + "api/health") -TimeoutSec 1
    if ($health.ok) { $backendHealthy = $true }
} catch {}

if (-not $backendHealthy) {
    & $uvExe sync --project $projectDir --quiet
    if ($LASTEXITCODE -ne 0) { throw "uv sync failed. See pyproject.toml and uv.lock." }
    $pythonExe = Join-Path $projectDir ".venv\Scripts\python.exe"
    if (-not (Test-Path -LiteralPath $pythonExe)) { throw "uv environment is missing .venv/Scripts/python.exe." }
    Start-Process -FilePath $pythonExe -ArgumentList @("-m", "dailypaper", "serve", "--port", "$backendPort") -WorkingDirectory $projectDir -WindowStyle Hidden -RedirectStandardOutput (Join-Path $logDir "backend.out.log") -RedirectStandardError (Join-Path $logDir "backend.err.log") | Out-Null
    for ($i = 0; $i -lt 400; $i++) {
        Start-Sleep -Milliseconds 250
        try {
            $health = Invoke-RestMethod -Uri ($backendUrl + "api/health") -TimeoutSec 1
            if ($health.ok) { $backendHealthy = $true; break }
        } catch {}
    }
    if ($backendHealthy) {
        $listener = Get-NetTCPConnection -LocalPort $backendPort -State Listen -ErrorAction SilentlyContinue | Select-Object -First 1
        if ($listener) { Set-Content -LiteralPath (Join-Path $dataDir "server.pid") -Value $listener.OwningProcess -Encoding ascii }
    }
}
if (-not $backendHealthy) { throw "DailyPaper backend failed to start. See runtime/logs/backend.err.log." }

$frontendHealthy = $false
try {
    $response = Invoke-WebRequest -Uri $frontendUrl -TimeoutSec 1 -UseBasicParsing
    if ($response.StatusCode -eq 200) { $frontendHealthy = $true }
} catch {}

if (-not $frontendHealthy) {
    if (-not (Test-Path -LiteralPath (Join-Path $frontendDir "node_modules"))) {
        & $npmExe install --prefix $frontendDir
        if ($LASTEXITCODE -ne 0) { throw "npm install failed in frontend/." }
    }
    $env:VITE_API_PROXY_TARGET = "http://127.0.0.1:$backendPort"
    Start-Process -FilePath $npmExe -ArgumentList @("run", "dev") -WorkingDirectory $frontendDir -WindowStyle Hidden -RedirectStandardOutput (Join-Path $logDir "frontend.out.log") -RedirectStandardError (Join-Path $logDir "frontend.err.log") | Out-Null
    for ($i = 0; $i -lt 200; $i++) {
        Start-Sleep -Milliseconds 250
        try {
            $response = Invoke-WebRequest -Uri $frontendUrl -TimeoutSec 1 -UseBasicParsing
            if ($response.StatusCode -eq 200) { $frontendHealthy = $true; break }
        } catch {}
    }
    if ($frontendHealthy) {
        $listener = Get-NetTCPConnection -LocalPort $frontendPort -State Listen -ErrorAction SilentlyContinue | Select-Object -First 1
        if ($listener) { Set-Content -LiteralPath (Join-Path $dataDir "frontend.pid") -Value $listener.OwningProcess -Encoding ascii }
    }
}
if (-not $frontendHealthy) { throw "DailyPaper frontend failed to start. See $logDir/frontend.err.log." }

if (-not $NoBrowser) { Start-Process $frontendUrl }
Write-Output ("DailyPaper is running: " + $frontendUrl)
Write-Output ("Backend API: " + $backendUrl)
Write-Output ("Database: " + $displayDb)
