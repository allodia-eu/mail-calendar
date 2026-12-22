#!/usr/bin/env pwsh
# Compiling the app to native code: finding the linker, and checking what was built.

# The .NET SDK finds the linker by running a Visual Studio script and reading back what it prints.
# That script calls a bare `vswhere`, which is on no PATH outside a Developer prompt, and the message
# saying so ends up inside the linker's path.
function Add-VsWhereToPath {
  $installer = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio\Installer'
  if (($env:PATH -split ';') -notcontains $installer) { $env:PATH = "$installer;$env:PATH" }
}

# Assert that a built package holds the app as native code (Mailcal.csproj, PublishAot).
#
# The packaging targets leave the native step out of a build that generates no package, and say
# nothing when they do: the result installs and runs, on the JIT. So this reads the container that
# ships. A native app carries neither its own managed assembly nor the runtime that would run one.

function Assert-NativeAppInPackage {
  param([Parameter(Mandatory)] [string] $Package)

  if (-not (Test-Path $Package)) { throw "Assert-NativeAppInPackage: no package at '$Package'" }
  Add-Type -AssemblyName System.IO.Compression.FileSystem

  $checked = 0
  # Each frame is a [name, byte[]] pair, so nested archives can be opened straight from memory.
  $pending = [System.Collections.Generic.Queue[object]]::new()
  $pending.Enqueue(@($Package, [System.IO.File]::ReadAllBytes($Package)))

  while ($pending.Count) {
    $label, $bytes = $pending.Dequeue()
    $zip = [System.IO.Compression.ZipArchive]::new([System.IO.MemoryStream]::new($bytes))
    try {
      $names = @($zip.Entries | ForEach-Object { $_.FullName })
      foreach ($entry in $zip.Entries | Where-Object { $_.FullName -match '(?i)\.(msix|msixbundle|appx)$' }) {
        $buf = [System.IO.MemoryStream]::new()
        $stream = $entry.Open()
        try { $stream.CopyTo($buf) } finally { $stream.Dispose() }
        $pending.Enqueue(@("$label!$($entry.FullName)", $buf.ToArray()))
      }
      if ($names -notcontains 'Mailcal.exe') { continue }
      $managed = @($names | Where-Object { $_ -match '(?i)^(Mailcal|coreclr|clrjit|System\.Private\.CoreLib)\.dll$' })
      if ($managed.Count) { throw "'$label' is not a native build: it holds $($managed -join ', ')" }
      $checked++
    }
    finally { $zip.Dispose() }
  }

  if ($checked -eq 0) { throw "Assert-NativeAppInPackage: found no Mailcal.exe inside '$Package'" }
  Write-Host "    Native app confirmed in $checked package(s)" -ForegroundColor DarkGray
}
