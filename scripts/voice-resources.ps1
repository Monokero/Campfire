# Runs only the offline synthetic resource probe and reads that child process's counters.
$ErrorActionPreference='Stop'
Set-Location -LiteralPath (Split-Path -Parent $PSScriptRoot)
$workspace=Join-Path $PWD '.tools\voice'
if(!(Test-Path -LiteralPath (Join-Path $workspace 'voice-pack'))){throw 'Missing local test pack.'}
$phase=Join-Path $workspace 'resource-phase.txt'
$prefix=Join-Path $workspace 'resource'
$target=(cargo test -p campfire-core --release --locked --offline --no-run --message-format=json -j 2 |ForEach-Object {$_ |ConvertFrom-Json}|Where-Object { $_.executable -and $_.target.name -eq 'campfire-core' }|Select-Object -Last 1).executable
if(!$target -or $LASTEXITCODE){throw 'No release test binary'}
Set-Content -LiteralPath $phase -Value 'start' -Encoding ascii
$proc=Start-Process -FilePath $target -ArgumentList 'voice_input::replay::resource_probe','--ignored','--nocapture' -WindowStyle Hidden -RedirectStandardOutput ($prefix+'.out') -RedirectStandardError ($prefix+'.err') -PassThru
$series=while(!$proc.HasExited){
  $proc.Refresh()
  if($proc.HasExited){break}
  $state=Get-Content -LiteralPath $phase -Raw -ErrorAction SilentlyContinue
  if($state) {
    [pscustomobject]@{phase=$state.Trim();privateMiB=[Math]::Round($proc.PrivateMemorySize64/1MB,2);workingMiB=[Math]::Round($proc.WorkingSet64/1MB,2);cpuMs=$proc.TotalProcessorTime.TotalMilliseconds;ms=[Math]::Round(([DateTime]::Now-$proc.StartTime).TotalMilliseconds)}
  }
  Start-Sleep -Milliseconds 75
}
$proc.WaitForExit()
Get-Content -LiteralPath ($prefix+'.out'),($prefix+'.err')
if($proc.ExitCode){throw 'Failed resource probe'}
$series|Export-Csv -NoTypeInformation -LiteralPath ($prefix+'.csv')
$series|Group-Object phase|ForEach-Object {
  $samples=$_.Group
  [pscustomobject]@{phase=$_.Name;privateMiB=$samples[-1].privateMiB;workingMiB=$samples[-1].workingMiB;peakMiB=($samples|Measure-Object -Property workingMiB -Maximum).Maximum;cpuMs=$samples[-1].cpuMs-$samples[0].cpuMs;durationMs=$samples[-1].ms-$samples[0].ms}
}|Format-Table
