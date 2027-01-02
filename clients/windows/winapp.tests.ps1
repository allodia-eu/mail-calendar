#!/usr/bin/env pwsh
# Tests for what winapp.ps1 hands to winapp, and how it reads winapp's answer. Run by
# build-and-run.ps1 (so the `windows` CI job gates them) and standalone:
#
#   ./winapp.tests.ps1
#
# Plain assertions rather than Pester, and exit code as the contract, for the reasons
# screenshot-frame.tests.ps1 gives: 0 all passed, 1 something failed.
#
# A press needs a desktop and a running app, so winapp itself is replaced by a stub that writes
# down every argument line it is given and answers as told: properly, with an error object, with a
# refusal on stderr, or with a bare non-zero exit.
[CmdletBinding()]
param()
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'winapp.ps1')
# Nothing here has a window to bring forward.
function Show-WinappWindow { param([long] $Window) }

$script:Failed = 0
$script:Passed = 0

function Assert-Equal($expected, $actual, [string] $what) {
  if ("$expected" -eq "$actual") {
    $script:Passed++
  }
  else {
    $script:Failed++
    Write-Host "  FAIL $what, expected <$expected>, got <$actual>" -ForegroundColor Red
  }
}

$Sandbox = Join-Path ([IO.Path]::GetTempPath()) "mailcal-winapp-tests-$PID"
New-Item -ItemType Directory -Force -Path $Sandbox | Out-Null
$Log = Join-Path $Sandbox 'asked.txt'
$Stub = Join-Path $Sandbox 'winapp.cmd'
Set-Content -LiteralPath $Stub -Encoding ascii -Value @'
@echo off
>>"%WINAPP_STUB_LOG%" echo %*
if "%WINAPP_STUB_MODE%"=="error" goto error
if "%WINAPP_STUB_MODE%"=="stderr" goto stderr
if "%WINAPP_STUB_MODE%"=="exit" goto exit
echo {"ok":true}
exit /b 0
:error
echo {"error":{"message":"Element is no longer accessible"}}
exit /b 1
:stderr
echo {"error":{"message":"foreground_not_target"}} 1>&2
exit /b 1
:exit
echo {"ok":false}
exit /b 3
'@
# Get-WinappPath answers from this once it is set, so nothing below reaches the real winapp.
$script:WinappPath = $Stub
$env:WINAPP_STUB_LOG = $Log
# Keys are written to the same log, so their order around the click can be read, and none is pressed.
function Send-WinappModifier([string] $Key, [switch] $Up) {
  Add-Content -LiteralPath $Log -Value "$Key $(if ($Up) { 'up' } else { 'down' })"
}

<#
.SYNOPSIS
Runs -Action against a stub answering in -Mode.
.OUTPUTS
Every argument line the stub was given, and the error that escaped, if any.
#>
function Invoke-Stubbed {
  param([scriptblock] $Action, [string] $Mode = 'ok')
  Remove-Item -LiteralPath $Log -ErrorAction SilentlyContinue
  $env:WINAPP_STUB_MODE = $Mode
  $thrown = ''
  try { [void](& $Action) }
  catch { $thrown = $_.Exception.Message }
  [pscustomobject]@{
    Asked = @(if (Test-Path -LiteralPath $Log) { Get-Content -LiteralPath $Log | ForEach-Object { $_.Trim() } })
    Thrown = $thrown
  }
}

try {
  # 1. A press at a point is a click at that point, in the window named, never a lookup.
  $r = Invoke-Stubbed { Invoke-WinappPress -Point 640, 360 -Window 4242 -Right }
  Assert-Equal 1 $r.Asked.Count 'a press asks winapp once'
  Assert-Equal 'ui click --at 640,360 --right -w 4242 --json' $r.Asked[0] 'a press clicks at its point'
  Assert-Equal '' $r.Thrown 'and nothing escapes'

  $r = Invoke-Stubbed { Invoke-WinappPress -Point 1, 2 -Window 7 -Double }
  Assert-Equal 'ui click --at 1,2 --double -w 7 --json' $r.Asked[0] 'a double press says so'

  $r = Invoke-Stubbed { Invoke-WinappPress -Point 1, 2 -Window 7 -Modifiers ctrl, shift }
  Assert-Equal 'ctrl down|shift down|ui click --at 1,2 -w 7 --json|shift up|ctrl up' ($r.Asked -join '|') 'keys are held around the press'

  $r = Invoke-Stubbed { Invoke-WinappPress -Point 1, 2 -Window 7 -Modifiers ctrl } -Mode 'error'
  Assert-Equal 'ctrl up' $r.Asked[-1] 'a press that failed still lets its keys go'

  $r = Invoke-Stubbed { Invoke-WinappPress -Point 1, 2 -Window 7 -Modifiers win }
  Assert-Equal 0 $r.Asked.Count 'an unknown key presses nothing'
  Assert-Equal $true ($r.Thrown -match 'Modifiers') "and is refused by name: '$($r.Thrown)'"

  # 2. A press is never repeated: it may have landed before the error was reported.
  $r = Invoke-Stubbed { Invoke-WinappPress -Point 1, 2 -Window 7 } -Mode 'error'
  Assert-Equal 1 $r.Asked.Count 'a press that failed is not asked again'
  Assert-Equal $true ($r.Thrown -match 'Element is no longer accessible') "and its failure escapes: '$($r.Thrown)'"

  # 3. A refusal can come on stderr, and is still a refusal.
  $r = Invoke-Stubbed { Invoke-Winapp send-keys @('esc') -Window 7 } -Mode 'stderr'
  Assert-Equal $true ($r.Thrown -match 'foreground_not_target') "a refusal on stderr escapes: '$($r.Thrown)'"

  # 4. A non-zero exit is a failure even when the answer carries no error object.
  $r = Invoke-Stubbed { Invoke-Winapp click @('--at', '1,2') -Window 7 } -Mode 'exit'
  Assert-Equal $true ($r.Thrown -match 'exited 3') "a bare non-zero exit escapes: '$($r.Thrown)'"
}
finally {
  Remove-Item Env:WINAPP_STUB_LOG, Env:WINAPP_STUB_MODE -ErrorAction SilentlyContinue
  Remove-Item -Recurse -Force -LiteralPath $Sandbox -ErrorAction SilentlyContinue
}

if ($script:Failed -gt 0) {
  Write-Host "==> winapp: $($script:Failed) failed, $($script:Passed) passed" -ForegroundColor Red
  exit 1
}
Write-Host "==> winapp: $($script:Passed) passed" -ForegroundColor Green
