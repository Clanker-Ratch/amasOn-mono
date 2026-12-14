<#
.SYNOPSIS
  Starts the driver part of the demo and opens its pages in the browser.

.DESCRIPTION
  - Installs what is missing and starts the web, through
    `start-demo.ps1 -WebOnly`.
  - Waits until the web answers on http://localhost:4200, then opens two tabs:
      /preview/send    the client preview: send a parcel, then use its menu to
                       go to the driver view and to tracking
      /driver          the real driver app (APP-01); log in as
                       delivery@amason.com with any password
  - If Rust is installed, opens a window with the fleet simulator printing
    the positions of the 10 vans in Malaga every 5 seconds. It needs neither
    the API nor .env.

  The preview keeps its sample data in memory, inside one tab: move between
  its pages with its menu, not with new tabs, or the parcel is lost. Close a
  window to stop that part.

.EXAMPLE
  ./scripts/start-driver-demo.ps1
#>

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$shell = (Get-Process -Id $PID).Path

& (Join-Path $PSScriptRoot 'start-demo.ps1') -WebOnly

if (Get-Command 'cargo' -ErrorAction SilentlyContinue) {
    Write-Host 'Starting the fleet simulator (positions only)...' -ForegroundColor Cyan
    $command = "`$Host.UI.RawUI.WindowTitle = 'amasOn simulator'; Set-Location '$root'; " +
        'cargo run -p simulator -- --stdout'
    Start-Process -FilePath $shell -ArgumentList '-NoExit', '-Command', $command | Out-Null
} else {
    Write-Host 'Simulator skipped: Rust (cargo) is not installed.' -ForegroundColor Yellow
}

# The first Angular build takes a while; the pages only make sense once it answers.
Write-Host 'Waiting for the web on http://localhost:4200...'
$deadline = (Get-Date).AddMinutes(10)
while ($true) {
    try {
        Invoke-WebRequest 'http://localhost:4200' -UseBasicParsing -TimeoutSec 3 | Out-Null
        break
    } catch {
        if ((Get-Date) -gt $deadline) { throw 'The web did not answer in 10 minutes. Check its window.' }
        Start-Sleep -Seconds 5
    }
}

# Only one preview tab: its sample data lives in that tab's memory.
foreach ($page in 'preview/send', 'driver') {
    Start-Process "http://localhost:4200/$page"
}

Write-Host ''
Write-Host 'Driver demo ready:' -ForegroundColor Green
Write-Host '  1. Preview tab, 'Send a parcel': send one and note its AMS-... code.'
Write-Host '  2. Same tab, 'Driver view': mark it out for delivery, then delivered.'
Write-Host '  3. Same tab, 'Track a parcel': search the code and show the new status.'
Write-Host '  4. Other tab, /driver: log in as delivery@amason.com to show the real driver app.'
