# Windows PowerShell 5.1. Local synthetic WAV files only, no player and no microphone.
$ErrorActionPreference = 'Stop'
$dir=Join-Path (Split-Path -Parent $PSScriptRoot) '.tools\voice\fixtures'
[void][IO.Directory]::CreateDirectory($dir)
$env:TEMP=$env:TMP=$dir
Add-Type -AssemblyName System.Runtime.WindowsRuntime
$cls=[Windows.Media.SpeechSynthesis.SpeechSynthesizer,Windows.Media.SpeechSynthesis,ContentType=WindowsRuntime]
$stream=[Windows.Media.SpeechSynthesis.SpeechSynthesisStream,Windows.Media.SpeechSynthesis,ContentType=WindowsRuntime]
$method=[System.WindowsRuntimeSystemExtensions].GetMethods() | Where-Object {
    $_.Name -eq 'AsTask' -and $_.IsGenericMethod -and $_.GetParameters().Count -eq 1 -and $_.GetGenericArguments().Count -eq 1 -and $_.GetParameters()[0].ParameterType.Name -like 'IAsyncOperation*'
} | Select-Object -First 1
$call=$method.MakeGenericMethod($stream)
$lines=Get-Content (Join-Path $PSScriptRoot 'voice-fixtures.json') -Raw -Encoding UTF8|ConvertFrom-Json
$tts=$cls::new()
$tts.Voice=$cls::AllVoices|Where-Object DisplayName -eq 'Microsoft Kangkang'|Select-Object -First 1
if(!$tts.Voice -or $tts.Voice.Language -ne 'zh-CN'){throw 'Test fixtures need a local Chinese Kangkang voice.'}
foreach ($line in $lines.PSObject.Properties) {
    $task=$call.Invoke($null,@($tts.SynthesizeTextToStreamAsync($line.Value)))
    $inputStream=[IO.WindowsRuntimeStreamExtensions]::AsStreamForRead($task.GetAwaiter().GetResult())
    $output=[IO.File]::Create((Join-Path $dir ($line.Name+'.wav')))
    try {$inputStream.CopyTo($output)} finally {$output.Dispose();$inputStream.Dispose()}
}
$tts.Dispose()
Write-Host "Synthetic fixtures ready in $dir"
