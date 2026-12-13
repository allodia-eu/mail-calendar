# The cargo features a Windows build must ask the shared core for. Dot-source this, then call
# Get-CoreCargoFeatures; it returns the arguments to splat into the cargo invocation, or nothing.
#
# There is one, and it is the Allodia sign-in. The code it turns on is source-available rather than
# GPL and the open tree must build without it, so it is an optional off-by-default dependency that
# an Allodia build asks for -- see BUILDING.md.
#
# It is derived from the registration rather than being a switch of its own, so the two halves
# cannot disagree: a build with the client id gets the code that uses it, and a build without one
# links nothing closed and offers no sign-in. The twin of `core_cargo_features` in
# scripts/dev/lib.sh and of the Gradle build's `credentialValue`.

# An injected build value: the environment's, then the repo's gitignored `.env`, the order and the
# file the core's own build script reads. Blank counts as absent, the way a CI run without access to
# the secrets sets the empty string rather than leaving the name unbound. The twin of
# `injected_value` in scripts/dev/lib.sh.
function Get-InjectedValue {
  param([Parameter(Mandatory = $true)][string]$Root, [Parameter(Mandatory = $true)][string]$Name)

  $value = [Environment]::GetEnvironmentVariable($Name)
  if ([string]::IsNullOrWhiteSpace($value)) {
    $envFile = Join-Path $Root '.env'
    if (Test-Path -LiteralPath $envFile) {
      foreach ($line in Get-Content -LiteralPath $envFile) {
        $trimmed = ($line.Trim()) -replace '^export\s+', ''
        # The last assignment wins, as it does for a shell that sources the file.
        if ($trimmed -match ('^' + [regex]::Escape($Name) + '\s*=\s*(.*)$')) {
          $value = $Matches[1].Trim().Trim('"', "'")
        }
      }
    }
  }
  if ([string]::IsNullOrWhiteSpace($value)) { return $null }
  return $value
}

function Get-CoreCargoFeatures {
  param([Parameter(Mandatory = $true)][string]$Root)

  if (-not (Get-InjectedValue -Root $Root -Name 'MAILCAL_ALLODIA_CLIENT_ID')) { return @() }
  return @('--features', 'allodia-license')
}
