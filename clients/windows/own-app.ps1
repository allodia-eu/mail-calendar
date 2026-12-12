# The running copies of the app that belong to this checkout, for the dev scripts to find and stop.
#
#   . "$PSScriptRoot/own-app.ps1"      # from clients/windows/
#   Stop-OwnApp                         # this checkout's app, and its MCP relay with -Relay
#   Assert-NoOtherDevApp                # before a launch
#
# A script stops only a process run from this checkout's build output. An installed copy (the Store
# or the direct-download package) is an MSIX: it rendezvouses on a single-instance key of its own
# (Program.SingleInstanceKey) and keeps its data in its package's sandbox (docs/windows-channels.md),
# so it is left running and is never in the way. Another checkout's debug build shares this one's
# key, so a launch beside it is handed to it and opens nothing: the script names it and stops, and
# quits no copy itself.

$script:OwnAppRepo = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
$script:OwnAppRoots = @(
  (Join-Path $script:OwnAppRepo 'clients\windows\Mailcal\bin\'),
  (Join-Path $script:OwnAppRepo 'target\')
)
$script:InstalledRoot = Join-Path $env:ProgramFiles 'WindowsApps\'

# Whether $Path lies under one of $Roots. A process whose path cannot be read (another user's, or
# elevated) has none, and is no one's here.
function Test-PathUnder([string] $Path, [string[]] $Roots) {
  if (-not $Path) { return $false }
  foreach ($root in $Roots) {
    if ($Path.StartsWith($root, [StringComparison]::OrdinalIgnoreCase)) { return $true }
  }
  return $false
}

<#
.SYNOPSIS
This checkout's running app (and with -Relay its MCP relay): processes whose executable is in its
build output.
#>
function Get-OwnApp([switch] $Relay) {
  $names = if ($Relay) { @('Mailcal', 'mailcal-mcp') } else { @('Mailcal') }
  @(Get-Process $names -ErrorAction SilentlyContinue | Where-Object { Test-PathUnder $_.Path $script:OwnAppRoots })
}

<#
.SYNOPSIS
Stops this checkout's running app (and with -Relay its MCP relay), and nothing else.
#>
function Stop-OwnApp([switch] $Relay) {
  $own = Get-OwnApp -Relay:$Relay
  if ($own.Count -gt 0) {
    $own | Stop-Process -Force
    # Let the OS release the exe and its libraries before anything copies over them or relaunches.
    Start-Sleep -Milliseconds 500
  }
}

<#
.SYNOPSIS
Throws, naming it, when a debug build from another checkout is running: it shares this build's
single-instance key, so a launch from here would be handed to it. An installed copy is no obstacle.
#>
function Assert-NoOtherDevApp {
  $other = @(Get-Process Mailcal -ErrorAction SilentlyContinue | Where-Object {
      $_.Path -and -not (Test-PathUnder $_.Path $script:OwnAppRoots) -and -not (Test-PathUnder $_.Path @($script:InstalledRoot))
    })
  if ($other.Count -gt 0) {
    $named = ($other | ForEach-Object { "  pid $($_.Id) $($_.Path)" }) -join "`n"
    throw "another copy of the app is running and would take this launch over:`n$named`nQuit it and run this again."
  }
}
