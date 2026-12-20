# Check the Windows setup program: install without questions, start the app,
# wait until its web app answers, then uninstall. It uses a server folder and
# a port of its own, so it never touches real courses. It is meant for a clean
# machine: it replaces, then removes, a GraderCraft that is already installed.
# Usage: packaging/check-windows-installer.ps1 <setup.exe>
param([Parameter(Mandatory)][string]$Setup)
$ErrorActionPreference = "Stop"
$port = 8198

# /S installs silently, for this user only, so no administrator is needed.
$install = Start-Process (Resolve-Path $Setup) -ArgumentList "/S" -Wait -PassThru
if ($install.ExitCode -ne 0) { throw "The setup program failed with code $($install.ExitCode)." }

$folder = Join-Path $env:LOCALAPPDATA "GraderCraft"
$exe = Join-Path $folder "gradercraft-desktop.exe"
if (-not (Test-Path $exe)) { throw "GraderCraft was not installed at $exe." }

$env:GRADERCRAFT_SERVER_HOME = Join-Path ([IO.Path]::GetTempPath()) "gradercraft-check-$PID"
$env:GRADERCRAFT_DESKTOP_PORT = "$port"
$app = Start-Process $exe -PassThru
try {
  $answered = $false
  foreach ($try in 1..60) {
    if ($app.HasExited) { throw "GraderCraft closed while starting, with code $($app.ExitCode)." }
    try {
      Invoke-WebRequest "http://127.0.0.1:$port/api/server" -TimeoutSec 5 | Out-Null
      $answered = $true
      break
    } catch { Start-Sleep -Seconds 1 }
  }
  if (-not $answered) { throw "GraderCraft did not answer within a minute." }
  $page = Invoke-WebRequest "http://127.0.0.1:$port/" -TimeoutSec 5
  if ($page.Content -notmatch "<html") { throw "The web app was not served." }
} finally {
  if (-not $app.HasExited) { Stop-Process -Id $app.Id -Force; $app.WaitForExit() }
}

Start-Process (Join-Path $folder "uninstall.exe") -ArgumentList "/S" -Wait
Write-Output "The Windows installer works: GraderCraft started and its web app answered."
