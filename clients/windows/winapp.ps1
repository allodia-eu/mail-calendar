#!/usr/bin/env pwsh
# Physical input for the running client, through Microsoft's `winapp ui` CLI.
#
# uia.ps1 dot-sources this, so every script that uses it has both halves:
#
#     $row = Get-MailRows | Select-Object -First 1   # FOUND in-process (uia.ps1)
#     Invoke-WinappClick $row -Right                  # PRESSED by winapp (here)
#
# A script finds an element in-process, with exact names and a scoped walk, and hands it here to be
# clicked, hovered, dragged or typed at. `winapp` does the pressing because it is DPI-aware and
# injects real pointer and keyboard input, so a press lands where it was aimed at any display
# scale. It is for driving the app by hand; the suites in Mailcal.UiTests send their own input
# (Driver/Input.cs).
#
# Why finding stays in-process: every `winapp` verb is a process of its own, 0.2–0.7 s a call, where
# an in-process read takes milliseconds. A check reads the tree many times and presses a handful,
# so the presses can pay that and the reads cannot. A batched in-process `winapp` is upstream work
# (microsoft/winappCli#824).
#
# A press is aimed at a POINT, the middle of the element found (`--at`), not handed over as a
# selector: the element is already found, and a lookup by winapp would walk the window a second
# time. The point is hit-tested here first, and a press whose point is on anything other than the
# element or something inside it is refused, so a row built below the fold or a control under a
# flyout is never pressed through whatever covers it. The wheel is the one verb without a point:
# `scroll` gets the element's AutomationId or name, scoped by its control type and class, and
# winapp refuses rather than guesses when more than one element answers.
#
# `-a <pid>` picks the FOREGROUND window when the app has more than one, so every call names the
# element's own top-level window with -w. A flyout is a window of its own (PopupHost).

$script:WinappMinimum = [version] '0.8.0'

function Get-WinappPath {
  if ($script:WinappPath) { return $script:WinappPath }
  $command = Get-Command winapp -ErrorAction SilentlyContinue
  if (-not $command) {
    throw "winapp is not installed, and every press here goes through it: winget install Microsoft.WinAppCLI"
  }
  $reported = (& $command.Source --version 2>$null | Select-Object -First 1) -replace '[^0-9.].*$', ''
  $version = $null
  if (-not [version]::TryParse($reported, [ref] $version) -or $version -lt $script:WinappMinimum) {
    throw "winapp $reported is older than $($script:WinappMinimum), which brought --at and the --type filter on every press: winget upgrade Microsoft.WinAppCLI"
  }
  $script:WinappPath = $command.Source
  $script:WinappPath
}

<#
.SYNOPSIS
Runs one `winapp ui` verb against -Window and returns its JSON answer as an object.
.DESCRIPTION
Throws when winapp reports an error or exits non-zero, and when it has not answered within
-TimeoutSec, killing it. A failed verb is never asked again: a press that failed partway may
already have landed, and repeating it would press twice.
#>
function Invoke-Winapp {
  param(
    [Parameter(Mandatory, Position = 0)] [string] $Verb,
    [Parameter(Position = 1)] [string[]] $Arguments = @(),
    [Parameter(Mandatory)] [long] $Window,
    [int] $TimeoutSec = 30
  )
  $start = [Diagnostics.ProcessStartInfo]::new((Get-WinappPath))
  foreach ($argument in @('ui', $Verb) + $Arguments + @('-w', "$Window", '--json')) {
    $start.ArgumentList.Add($argument)
  }
  $start.RedirectStandardOutput = $true
  $start.RedirectStandardError = $true
  $start.UseShellExecute = $false
  $process = [Diagnostics.Process]::Start($start)
  $out = $process.StandardOutput.ReadToEndAsync()
  $err = $process.StandardError.ReadToEndAsync()
  if (-not $process.WaitForExit($TimeoutSec * 1000)) {
    $process.Kill($true)
    throw "winapp ui $Verb $($Arguments -join ' ') did not answer within ${TimeoutSec}s"
  }
  # An answer is JSON on stdout, but a refusal can arrive as JSON on stderr instead.
  $answer = $null
  foreach ($text in @($out.Result.Trim(), $err.Result.Trim())) {
    if ($answer) { break }
    try { $answer = $text | ConvertFrom-Json -Depth 50 } catch { }
  }
  if (-not $answer) {
    throw "winapp ui $Verb answered with no JSON (exit $($process.ExitCode)): $($out.Result.Trim()) $($err.Result.Trim())"
  }
  if ($answer.error) { throw "winapp ui ${Verb}: $($answer.error.message)" }
  if ($process.ExitCode -ne 0) {
    throw "winapp ui $Verb $($Arguments -join ' ') exited $($process.ExitCode): $($out.Result.Trim()) $($err.Result.Trim())"
  }
  $answer
}

<#
.SYNOPSIS
The handle of the top-level window -Element is drawn in.
#>
function Get-UiaWindowHandle {
  param([Parameter(Mandatory, Position = 0)] [object] $Element)
  $walker = [System.Windows.Automation.TreeWalker]::ControlViewWalker
  $root = [System.Windows.Automation.AutomationElement]::RootElement
  $node = $Element
  while ($true) {
    $parent = $walker.GetParent($node)
    if (-not $parent -or $parent -eq $root) { break }
    $node = $parent
  }
  $handle = $node.Current.NativeWindowHandle
  if (-not $handle) { throw "'$($Element.Current.Name)' is in no window with a handle" }
  [long] $handle
}

<#
.SYNOPSIS
Brings -Window to the front, unless it is there already.
.DESCRIPTION
winapp refuses to press or type into a window that is not in front, rather than act on the wrong
one. Windows in turn lets a process take the front only when it was the last to send input, so a
plain SetForegroundWindow from this script, and winapp's own `screenshot --focus`, are refused
while the user, or the launch that just failed to take the front, owns it. When it is refused, a
keystroke makes this script the last to send input, and the request after it is granted. That key
reaches whichever window is in front, which is then someone else's, so it is 0xE8: Windows assigns
it to nothing, and no window acts on it.
Throws when the window is still not in front, because every press after it would be refused.
#>
function Show-WinappWindow {
  param([Parameter(Mandatory, Position = 0)] [long] $Window)
  $target = [IntPtr] $Window
  if ([Allodia.UiaDpi]::GetForegroundWindow() -eq $target) { return }
  if (-not [Allodia.UiaDpi]::SetForegroundWindow($target)) {
    [Allodia.UiaDpi]::keybd_event(0xE8, 0, 0, [UIntPtr]::Zero)   # down
    [Allodia.UiaDpi]::keybd_event(0xE8, 0, 2, [UIntPtr]::Zero)   # KEYEVENTF_KEYUP
    [void][Allodia.UiaDpi]::SetForegroundWindow($target)
  }
  $timer = [Diagnostics.Stopwatch]::StartNew()
  while ([Allodia.UiaDpi]::GetForegroundWindow() -ne $target) {
    if ($timer.ElapsedMilliseconds -gt 2000) { throw "window $Window would not come to the front" }
    Start-Sleep -Milliseconds 50
  }
  Start-Sleep -Milliseconds 300
}

<#
.SYNOPSIS
The middle of -Element in physical screen pixels, as @(x, y), once it is shown to be what a press
there would land on.
.DESCRIPTION
Throws when the element is not on screen, and when the element at that point is neither -Element
nor inside it: a list builds rows below its fold, which have bounds and are not shown, and a
flyout or dialog can cover a control that is still in the tree.
#>
function Get-WinappPoint {
  param([Parameter(Mandatory, Position = 0)] [object] $Element)
  $current = $Element.Current
  $bounds = $current.BoundingRectangle
  if ($bounds.IsEmpty -or [double]::IsInfinity($bounds.X) -or $current.IsOffscreen) {
    throw "'$($current.Name)' is not on screen, so there is nothing to press"
  }
  $x = [int] [Math]::Floor($bounds.X + $bounds.Width / 2)
  $y = [int] [Math]::Floor($bounds.Y + $bounds.Height / 2)
  $hit = [System.Windows.Automation.AutomationElement]::FromPoint([System.Windows.Point]::new($x, $y))
  $walker = [System.Windows.Automation.TreeWalker]::ControlViewWalker
  for ($node = $hit; $node; $node = $walker.GetParent($node)) {
    if ($node -eq $Element) { return @($x, $y) }
  }
  # From this process, FromPoint stops at the native window a WinUI island draws in and does not
  # descend into its content, so a hit on one of the element's own island windows (the site bridge
  # and its input site, never the top-level window, whose own surface is the title bar) is a hit on
  # the element. A flyout draws in a top-level window of its own, so one over the element answers
  # with its own island and is refused.
  $root = [System.Windows.Automation.AutomationElement]::RootElement
  $hitWindow = $hit.Current.NativeWindowHandle
  for ($node = $walker.GetParent($Element); $hitWindow -and $node; $node = $walker.GetParent($node)) {
    if ($walker.GetParent($node) -eq $root) { break }
    if ($node.Current.NativeWindowHandle -eq $hitWindow) { return @($x, $y) }
  }
  $over = "$($hit.Current.ControlType.ProgrammaticName -replace '^ControlType\.', '') '$($hit.Current.Name)'"
  throw "the middle of '$($current.Name)' ($x,$y) is covered by $over, which a press there would land on"
}

<#
.SYNOPSIS
Clicks the middle of -Element with the mouse: a left click, a right click, or a double click.
-Modifiers holds keys during it: ctrl adds a row to a selection, shift selects a range.
#>
function Invoke-WinappClick {
  param(
    [Parameter(Mandatory, Position = 0)] [object] $Element,
    [switch] $Right,
    [switch] $Double,
    [ValidateSet('ctrl', 'shift')] [string[]] $Modifiers = @()
  )
  $press = @{ Point = Get-WinappPoint $Element; Window = Get-UiaWindowHandle $Element; Right = $Right; Double = $Double }
  if ($Modifiers) { $press.Modifiers = $Modifiers }
  Invoke-WinappPress @press
}

<#
.SYNOPSIS
Clicks the mouse at -Point (physical screen pixels) in -Window: a left click, a right click, or a
double click, with -Modifiers held during it.
.DESCRIPTION
For a press that has to land on a part of a control rather than its middle, the header line of an
open folder row whose bounds take in its subfolders, or inside the composer's page, where winapp
cannot press an element by selector. Nothing is hit-tested: the caller chose the point.
#>
function Invoke-WinappPress {
  param(
    [Parameter(Mandatory)] [int[]] $Point,
    [Parameter(Mandatory)] [long] $Window,
    [switch] $Right,
    [switch] $Double,
    [ValidateSet('ctrl', 'shift')] [string[]] $Modifiers = @()
  )
  $arguments = @('--at', "$($Point[0]),$($Point[1])")
  if ($Right) { $arguments += '--right' }
  if ($Double) { $arguments += '--double' }
  Show-WinappWindow $Window
  $held = [System.Collections.Generic.Stack[string]]::new()
  try {
    foreach ($key in $Modifiers) {
      $held.Push($key)
      Send-WinappModifier $key
    }
    [void](Invoke-Winapp click $arguments -Window $Window)
    # The app reads the keys when it handles the click, which is after winapp has answered.
    if ($held.Count) { Start-Sleep -Milliseconds 100 }
  }
  finally {
    while ($held.Count) { Send-WinappModifier $held.Pop() -Up }
  }
}

<#
.SYNOPSIS
Presses a modifier key, or with -Up lets it go.
.DESCRIPTION
Not winapp's own `click --modifiers`: it sends the keys and the click in one burst, and a WinUI list
reads the keys only after they are up again, so a Ctrl+click there replaces the selection
(microsoft/winappCli#1687).
#>
function Send-WinappModifier {
  param(
    [Parameter(Mandatory, Position = 0)] [ValidateSet('ctrl', 'shift')] [string] $Key,
    [switch] $Up
  )
  $virtual = @{ shift = 0x10; ctrl = 0x11 }[$Key]
  [Allodia.UiaDpi]::keybd_event($virtual, 0, $(if ($Up) { 2 } else { 0 }), [UIntPtr]::Zero)
}

<#
.SYNOPSIS
Moves the pointer onto the middle of -Element and rests there for -DwellMs.
.DESCRIPTION
Real pointer input, so the element under it gets its pointer-over: hovering a button with a tooltip
raises the tooltip. A cursor warp does not, which is why a hover is never a SetCursorPos.
#>
function Invoke-WinappHover {
  param([Parameter(Mandatory, Position = 0)] [object] $Element, [int] $DwellMs = 800)
  $point = Get-WinappPoint $Element
  $window = Get-UiaWindowHandle $Element
  Show-WinappWindow $window
  [void](Invoke-Winapp hover @('--at', "$($point[0]),$($point[1])", '--dwell-time', "$DwellMs") -Window $window)
}

<#
.SYNOPSIS
Presses on the middle of -From, moves to -ToPoint (physical screen pixels), and lets go after -DwellMs.
.DESCRIPTION
A point rather than an element at the far end, because a drop target is often a part of a control
rather than its middle: an open folder's row covers its subfolders too.
#>
function Invoke-WinappDrag {
  param(
    [Parameter(Mandatory)] [object] $From,
    [Parameter(Mandatory)] [int[]] $ToPoint,
    [int] $DwellMs = 400
  )
  $point = Get-WinappPoint $From
  $arguments = @("$($point[0]),$($point[1])", "$($ToPoint[0]),$($ToPoint[1])", '--dwell-ms', "$DwellMs")
  $window = Get-UiaWindowHandle $From
  Show-WinappWindow $window
  [void](Invoke-Winapp drag $arguments -Window $window)
}

<#
.SYNOPSIS
Turns the mouse wheel over -Element by -Notches: positive is up, negative is down. With
-Horizontal, the tilt wheel: positive is right, negative is left.
.DESCRIPTION
`scroll` takes no point, so the element goes to winapp as its AutomationId, or its name when it has
none, with its control type and class, and winapp refuses when that answers for more than one
element.
#>
function Invoke-WinappWheel {
  param(
    [Parameter(Mandatory, Position = 0)] [object] $Element,
    [Parameter(Mandatory)] [int] $Notches,
    [switch] $Horizontal
  )
  $current = $Element.Current
  $query = if ($current.AutomationId) { $current.AutomationId } else { $current.Name }
  if (-not $query) {
    throw "an element with neither an AutomationId nor a name cannot be handed to winapp ($($current.ControlType.ProgrammaticName)); wheel over its named parent instead"
  }
  $arguments = @($query, '--type', ($current.ControlType.ProgrammaticName -replace '^ControlType\.', ''))
  if ($current.ClassName) { $arguments += @('--class-name', $current.ClassName) }
  $arguments += @($(if ($Horizontal) { '--wheel-horizontal' } else { '--wheel' }), "$Notches")
  $window = Get-UiaWindowHandle $Element
  Show-WinappWindow $window
  [void](Invoke-Winapp scroll $arguments -Window $window)
}

<#
.SYNOPSIS
Types -Keys at whatever holds keyboard focus in -Window, as real keystrokes.
.DESCRIPTION
winapp's key syntax: named keys and chords as tokens (`esc`, `ctrl+a`, `enter`), or -Text to type the
argument as written. Sent as real input (`--via send-input`), because WinUI's controls are windowless
and ignore the posted messages winapp sends by default, and an accelerator fires only on real input.
Real input goes to whatever window is in front, so -Window is brought forward first
(Show-WinappWindow).
#>
function Send-WinappKeys {
  param(
    [Parameter(Mandatory, Position = 0)] [string] $Keys,
    [long] $Window = [long] (Get-MailcalWindow).Current.NativeWindowHandle,
    [switch] $Text
  )
  Show-WinappWindow $Window
  $arguments = @($Keys, '--via', 'send-input')
  if ($Text) { $arguments += '--verbatim' }
  [void](Invoke-Winapp send-keys $arguments -Window $Window)
}
