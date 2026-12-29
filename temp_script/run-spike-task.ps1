# Register + run a highest-privilege scheduled task to run the spike.
$ws = Split-Path -Parent $PSScriptRoot
$core = Join-Path $ws 'core'
$exe = Join-Path $core 'target\release\spike-usn.exe'
$out = Join-Path $core 'spike-result.txt'
$taskName = 'zc_spike_elev'

if (Test-Path $out) { Remove-Item $out -Force }
schtasks /delete /tn $taskName /f 2>$null | Out-Null

$action = New-ScheduledTaskAction -Execute "$env:ComSpec" -Argument "/c `"$exe`" D:\ > `"$out`" 2>&1"
$principal = New-ScheduledTaskPrincipal -UserId $env:USERNAME -LogonType Interactive -RunLevel Highest
Register-ScheduledTask -TaskName $taskName -Action $action -Principal $principal -Force | Out-Null
Write-Host "Task registered. Starting..."
Start-ScheduledTask -TaskName $taskName

$deadline = (Get-Date).AddSeconds(120)
while ((Get-Date) -lt $deadline) {
  Start-Sleep -Seconds 2
  if (Test-Path $out) { break }
}
Start-Sleep -Seconds 1
if (Test-Path $out) {
  Write-Host "---- spike result ----"
  Get-Content $out -Encoding UTF8
} else {
  $info = Get-ScheduledTaskInfo -TaskName $taskName -ErrorAction SilentlyContinue
  Write-Host "No result file. LastTaskResult: $($info.LastTaskResult)"
}
schtasks /delete /tn $taskName /f 2>$null | Out-Null
