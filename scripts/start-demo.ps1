<#
.SYNOPSIS
  Starts everything the sprint demo needs, each part in its own window.

.DESCRIPTION
  - Tools: installs Node.js LTS and Rust with winget when they are missing
    (Rust only when the API is wanted). Rust on Windows also needs the
    "Desktop development with C++" workload of Visual Studio Build Tools.
  - Web (always): runs `npm ci` when its dependencies are missing or the
    lockfile changed, then `npm start` on http://localhost:4200.
  - Mailpit (if Docker is running): `docker compose up -d --wait`, the local
    mail capture on http://127.0.0.1:8025.
  - API (only if `.env` exists at the repository root and Cargo is installed):
    `cargo run -p api` on 127.0.0.1:3000. The script only checks that `.env`
    exists; it never reads it.
  - Simulator (only if the API starts and SIMULATOR_TOKEN is set in this
    shell): the 10 vans in Málaga, 10 times faster than real time.

  Close a window to stop that part.

.PARAMETER WebOnly
  Starts only the web, for the screens that use sample data.

.EXAMPLE
  ./scripts/start-demo.ps1
.EXAMPLE
  ./scripts/start-demo.ps1 -WebOnly
#>
param([switch]$WebOnly)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
# The same PowerShell that runs this script opens the other windows.
$shell = (Get-Process -Id $PID).Path

function Start-Part([string]$title, [string]$folder, [string]$command) {
    Write-Host "Starting $title..." -ForegroundColor Cyan
    $script = "`$Host.UI.RawUI.WindowTitle = 'amasOn $title'; Set-Location '$folder'; $command"
    Start-Process -FilePath $shell -ArgumentList '-NoExit', '-Command', $script | Out-Null
}

function Test-Command([string]$name) {
    return [bool](Get-Command $name -ErrorAction SilentlyContinue)
}

# A tool installed by winget is not on this shell's PATH until it is reloaded.
function Update-Path {
    $env:Path = [Environment]::GetEnvironmentVariable('Path', 'Machine') + ';' +
        [Environment]::GetEnvironmentVariable('Path', 'User')
}

function Install-Tool([string]$command, [string]$wingetId, [string]$name) {
    if (Test-Command $command) { return $true }
    if (-not (Test-Command 'winget')) {
        Write-Host "$name is not installed and winget is not available. Install it by hand." -ForegroundColor Yellow
        return $false
    }
    Write-Host "Installing $name with winget..." -ForegroundColor Cyan
    # Out-Host keeps winget's output out of the return value.
    winget install --id $wingetId --exact --silent --accept-package-agreements --accept-source-agreements | Out-Host
    Update-Path
    return (Test-Command $command)
}

# True if Docker is installed and its engine answers. Windows PowerShell turns
# a native command's error output into a terminating error under 'Stop', so
# the check runs with 'Continue' and reads the exit code instead.
function Test-Docker {
    if (-not (Test-Command 'docker')) { return $false }
    $previous = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    try { docker info *> $null; return ($LASTEXITCODE -eq 0) }
    finally { $ErrorActionPreference = $previous }
}

# --- Web ---------------------------------------------------------------
if (-not (Install-Tool 'npm' 'OpenJS.NodeJS.LTS' 'Node.js')) {
    throw 'Node.js is needed for the web. Install Node.js 22 or 24 and run this script again.'
}
$web = Join-Path $root 'web'
# npm ci deletes node_modules and takes a while, so only when needed: the
# first time, or when the lockfile is newer than the last install.
$installed = Join-Path $web 'node_modules/.package-lock.json'
$lockfile = Join-Path $web 'package-lock.json'
$needsInstall = -not (Test-Path $installed) -or
    (Get-Item $lockfile).LastWriteTime -gt (Get-Item $installed).LastWriteTime
$install = if ($needsInstall) { 'npm ci; ' } else { '' }
Start-Part 'web' $web "${install}npm start"

# --- Mailpit -----------------------------------------------------------
if (Test-Docker) {
    Write-Host 'Starting Mailpit (docker compose)...' -ForegroundColor Cyan
    Push-Location $root
    try { docker compose up -d --wait } finally { Pop-Location }
} else {
    Write-Host 'Mailpit skipped: Docker is not running.' -ForegroundColor Yellow
}

# --- API and simulator -----------------------------------------------------
$apiStarted = $false
if ($WebOnly) {
    Write-Host 'API and simulator skipped (-WebOnly).' -ForegroundColor Yellow
} elseif (-not (Test-Path (Join-Path $root '.env'))) {
    Write-Host 'API and simulator skipped: there is no .env at the repository root.' -ForegroundColor Yellow
    Write-Host '  Copy .env.example to .env and ask the database team for DATABASE_URL (see docs/development.md).'
} elseif (-not (Install-Tool 'cargo' 'Rustlang.Rustup' 'Rust')) {
    Write-Host 'API and simulator skipped: Rust (cargo) is not installed.' -ForegroundColor Yellow
} else {
    # Cargo downloads and builds the Rust dependencies on the first run.
    Start-Part 'API' $root 'cargo run -p api'
    $apiStarted = $true
}

if ($apiStarted) {
    if (-not $env:SIMULATOR_TOKEN) {
        Write-Host 'Simulator skipped: SIMULATOR_TOKEN is not set in this shell.' -ForegroundColor Yellow
        Write-Host '  Issue one with: cargo run -p api -- --issue-simulator-token USER_ID'
    } else {
        Write-Host 'Waiting for the API on port 3000 (the first build takes a few minutes)...'
        $deadline = (Get-Date).AddMinutes(10)
        while (-not (Test-NetConnection 127.0.0.1 -Port 3000 -InformationLevel Quiet -WarningAction SilentlyContinue)) {
            if ((Get-Date) -gt $deadline) { throw 'The API did not open port 3000 in 10 minutes. Check its window.' }
            Start-Sleep -Seconds 5
        }
        # The new window inherits SIMULATOR_TOKEN from this shell.
        Start-Part 'simulator' $root 'cargo run -p simulator -- --url ws://localhost:3000/ws/positions --speed 10'
    }
}

Write-Host ''
Write-Host 'Web: http://localhost:4200 (it opens when the first build ends).' -ForegroundColor Green
Write-Host 'Log in as sales@amason.com, logistics@amason.com, accounting@amason.com or'
Write-Host 'administration@amason.com with any password.'
