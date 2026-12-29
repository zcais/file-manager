# Run T2 spike elevated (UAC prompt). ASCII-only source to avoid PS1 encoding issues.
$ErrorActionPreference = 'Stop'
$ws = Split-Path -Parent $PSScriptRoot
$core = Join-Path $ws 'core'
$exe = Join-Path $core 'target\release\spike-usn.exe'
$out = Join-Path $core 'spike-result.txt'
if (Test-Path $out) { Remove-Item $out -Force }
$cmd = "/c `"$exe`" D:\ > `"$out`" 2>&1"
Write-Host "Requesting elevation (approve the UAC prompt)..."
Start-Process -FilePath $env:ComSpec -ArgumentList $cmd -Verb RunAs -Wait
if (Test-Path $out) {
  Write-Host "---- spike result ----"
  Get-Content $out -Encoding UTF8
} else {
  Write-Host "No result file: UAC was likely declined."
}
