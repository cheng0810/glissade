# Presses the media keys of the film that media_keys_test.py plays, as keyboards and headphones do.
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Runtime.WindowsRuntime
$asTask = [System.WindowsRuntimeSystemExtensions].GetMethods() | Where-Object {
    $_.Name -eq 'AsTask' -and $_.GetParameters().Count -eq 1 -and $_.GetParameters()[0].ParameterType.Name -eq 'IAsyncOperation`1'
} | Select-Object -First 1
function Wait-Operation($operation, $type) {
    $task = $asTask.MakeGenericMethod($type).Invoke($null, @($operation))
    $null = $task.Wait(5000)
    $task.Result
}
$managerType = [Windows.Media.Control.GlobalSystemMediaTransportControlsSessionManager, Windows.Media.Control, ContentType = WindowsRuntime]
$mediaType = [Windows.Media.Control.GlobalSystemMediaTransportControlsSessionMediaProperties, Windows.Media.Control, ContentType = WindowsRuntime]
$manager = Wait-Operation ($managerType::RequestAsync()) $managerType
function Get-Number($session) {
    try { $title = (Wait-Operation ($session.TryGetMediaPropertiesAsync()) $mediaType).Title } catch { return }
    if ($title -match '^glissade media keys (\d)\.mkv$') { $Matches[1] }
}
$session = $null
for ($try = 0; $try -lt 50 -and -not $session; $try++) {
    $session = $manager.GetSessions() | Where-Object { Get-Number $_ } | Select-Object -First 1
    if (-not $session) { Start-Sleep -Milliseconds 100 }
}
if (-not $session) { throw 'Windows does not know the film.' }
function Get-Neighbors {
    $controls = $session.GetPlaybackInfo().Controls
    "next=$($controls.IsNextEnabled) previous=$($controls.IsPreviousEnabled)"
}
function Send-Key($name, $expected) {
    $null = Wait-Operation ($session."Try${name}Async"()) ([bool])
    for ($try = 0; $try -lt 30; $try++) {
        $state = "$(Get-Number $session) $($session.GetPlaybackInfo().PlaybackStatus)"
        if ($state -eq $expected) { break }
        Start-Sleep -Milliseconds 100
    }
    "${name}: $state"
    # The folder is read on a thread.
    Start-Sleep -Milliseconds 300
}
"$(Get-Number $session) $($session.GetPlaybackInfo().PlaybackStatus) $(Get-Neighbors)"
Send-Key Pause '1 Paused'
Send-Key Play '1 Playing'
Send-Key TogglePlayPause '1 Paused'
Send-Key Play '1 Playing'
Send-Key SkipNext '2 Playing'
Get-Neighbors
Send-Key SkipPrevious '1 Playing'
