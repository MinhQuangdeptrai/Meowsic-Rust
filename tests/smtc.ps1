# Run with Windows PowerShell 5.1 after cargo build. Requires sqlite3 on PATH.
param([string]$ExePath = "$PSScriptRoot\..\target\debug\meowsic.exe", [switch]$Measure)
$ErrorActionPreference="Stop"
Add-Type -AssemblyName System.Runtime.WindowsRuntime
$managerType=[Windows.Media.Control.GlobalSystemMediaTransportControlsSessionManager,Windows.Media.Control,ContentType=WindowsRuntime]
$await=[System.WindowsRuntimeSystemExtensions].GetMethods() | Where-Object { $_.Name -eq "AsTask" -and $_.IsGenericMethod -and $_.GetParameters().Count -eq 1 -and $_.GetParameters()[0].ParameterType.Name -eq 'IAsyncOperation`1' } | Select-Object -First 1
function Wait-WinRT($op,[type]$type) {
    $task=$await.MakeGenericMethod($type).Invoke($null,@($op))
    if (!$task.Wait(5000)) {throw "WinRT timed out"}
    $task.Result
}
$manager=Wait-WinRT ($managerType::RequestAsync()) $managerType

function New-SilentTrack($path, $title) {
    # 30 seconds of mono PCM and RIFF INFO tags. Even-sized, null-terminated fields.
    $writer = [IO.BinaryWriter]::new([IO.File]::OpenWrite($path))
    function Write-Ascii($value) { $writer.Write([Text.Encoding]::ASCII.GetBytes($value)) }
    try {
        Write-Ascii "RIFF"
        $writer.Write(0)
        Write-Ascii "WAVEfmt "
        $writer.Write(16)
        $writer.Write([int16]1)
        $writer.Write([int16]1)
        $writer.Write(8000)
        $writer.Write(16000)
        $writer.Write([int16]2)
        $writer.Write([int16]16)
        Write-Ascii "data"
        $writer.Write(480000)
        $writer.Write([byte[]]::new(480000))
        Write-Ascii "LIST"
        $writer.Write(36)
        Write-Ascii "INFOINAM"
        $writer.Write(8)
        Write-Ascii "$title`0"
        Write-Ascii "IART"
        $writer.Write(8)
        Write-Ascii "Meowsic`0"
        $size = [int]($writer.BaseStream.Length - 8)
        $writer.BaseStream.Position = 4
        $writer.Write($size)
    } finally { $writer.Dispose() }
}

function Wait-Check($label, [scriptblock]$check) {
    $timer = [Diagnostics.Stopwatch]::StartNew()
    do {
        if (& $check) { Write-Host "OK $label"; return }
        Start-Sleep -Milliseconds 100
    } while ($timer.ElapsedMilliseconds -lt 6000)
    throw "Timeout waiting for $label"
}
function Get-ProbeSession {
    $manager.GetSessions() | Where-Object { $_.SourceAppUserModelId -eq $name }
}
function Test-Track($title) {
    $tags = Wait-WinRT ($session.TryGetMediaPropertiesAsync()) ([Windows.Media.Control.GlobalSystemMediaTransportControlsSessionMediaProperties,Windows.Media.Control,ContentType=WindowsRuntime])
    $tags.Title -eq $title -and $tags.Artist -eq "Meowsic" -and $session.GetTimelineProperties().EndTime.TotalSeconds -eq 30
}
function Invoke-Control($operation) {
    if (!(Wait-WinRT $operation ([bool]))) { throw "Windows rejected SMTC request" }
}
function Get-PositionMs { $session.GetTimelineProperties().Position.TotalMilliseconds }
function Measure-Playback($label) {
    Start-Sleep -Milliseconds 800
    $p.Refresh()
    $cpu = $p.TotalProcessorTime.TotalSeconds
    $initial = @(Get-Content $log | Where-Object { $_ -like "FRAME *" }).Count
    $timer = [Diagnostics.Stopwatch]::StartNew()
    Start-Sleep -Seconds 6
    $p.Refresh()
    $seconds = $timer.Elapsed.TotalSeconds
    $frames = @(Get-Content $log | Where-Object { $_ -like "FRAME *" }).Count - $initial
    $percent = ($p.TotalProcessorTime.TotalSeconds - $cpu) * 100 / $seconds / [Environment]::ProcessorCount
    Write-Host ("{0} {1:N1}s working set {2:N1} MiB private {3:N1} MiB CPU {4:N2}% UI {5:N2} frames/s" -f $label, $seconds, ($p.WorkingSet64 / 1MB), ($p.PrivateMemorySize64 / 1MB), $percent, ($frames / $seconds))
}

# A unique executable name identifies this session even if another player is running.
$name = "meowsic-$([guid]::NewGuid().ToString('N')).exe"
$root = (New-Item -ItemType Directory -Path (Join-Path (Split-Path (Resolve-Path $ExePath)) $name.Replace('.exe','.test'))).FullName
$oldLocal = $env:LOCALAPPDATA
$oldBackend = $env:WGPU_BACKEND
$p = $null
try {
    $env:LOCALAPPDATA = $root
    $env:WGPU_BACKEND = "dx12"
    $dbDir = (New-Item -ItemType Directory -Path "$root\Meowsic-Rust").FullName
    New-SilentTrack "$root\a.wav" "Track A"
    New-SilentTrack "$root\b.wav" "Track B"
    $sqlPath = $root.Replace("'", "''")
    $sql = @"
CREATE TABLE songs(path TEXT PRIMARY KEY, liked INTEGER NOT NULL DEFAULT 0);
CREATE TABLE playback_queue(path TEXT UNIQUE NOT NULL);
INSERT INTO songs(path) VALUES('$sqlPath\a.wav'),('$sqlPath\b.wav');
INSERT INTO playback_queue SELECT path FROM songs ORDER BY rowid;
"@
    & sqlite3.exe "$dbDir\library.db" $sql
    if ($LASTEXITCODE) { throw "Failed to create temporary library" }
    Copy-Item -LiteralPath $ExePath -Destination "$root\$name"
    if (Get-ProbeSession) { throw "Unexpected session collision" }
    $log = "$root\frames.log"
    $extra = @{}
    if ($Measure) { $extra.ArgumentList = "--measure" }
    $start = [Diagnostics.Stopwatch]::StartNew()
    $p = Start-Process -FilePath "$root\$name" -WindowStyle Hidden -PassThru @extra -RedirectStandardOutput $log -RedirectStandardError "$root\stderr.log"
    # Windows PowerShell needs a retained process handle to read ExitCode after redirection.
    $null = $p.Handle
    Write-Host "Probe PID $($p.Id) $name"
    if ($Measure) {
        while ($start.ElapsedMilliseconds -lt 10000 -and !(Select-String -Path $log -SimpleMatch "UI_READY" -Quiet)) {
            Start-Sleep -Milliseconds 20
        }
        if ($start.ElapsedMilliseconds -ge 10000) { throw "Missing UI_READY" }
        Write-Host "Second UI frame observed after $($start.ElapsedMilliseconds) ms"
        Measure-Playback "Idle"
    }
    Wait-Check "attach" { !$p.HasExited -and @(Get-ProbeSession).Count -eq 1 }
    $session = Get-ProbeSession
    Invoke-Control ($session.TryPlayAsync())
    Wait-Check "play, title, artist and duration" { $session.GetPlaybackInfo().PlaybackStatus -eq "Playing" -and (Test-Track "Track A") }
    Wait-Check "timeline advancing" { (Get-PositionMs) -ge 1000 }
    if ($Measure) { Measure-Playback "Playback" }
    Invoke-Control ($session.TryPauseAsync())
    Wait-Check "pause" { $session.GetPlaybackInfo().PlaybackStatus -eq "Paused" }
    foreach ($ms in 12000, 12600) {
        Invoke-Control ($session.TryChangePlaybackPositionAsync([long]$ms * 10000))
        Wait-Check "paused seek to $ms ms" { [Math]::Abs((Get-PositionMs) - $ms) -lt 100 -and $session.GetPlaybackInfo().PlaybackStatus -eq "Paused" }
    }
    Invoke-Control ($session.TryPlayAsync())
    Wait-Check "resume from seek" { $session.GetPlaybackInfo().PlaybackStatus -eq "Playing" -and (Get-PositionMs) -ge 13000 }
    Invoke-Control ($session.TrySkipNextAsync())
    Wait-Check "next" { Test-Track "Track B" }
    Invoke-Control ($session.TrySkipPreviousAsync())
    Wait-Check "previous" { Test-Track "Track A" }
    Invoke-Control ($session.TryStopAsync())
    Wait-Check "stop maps to pause" { $session.GetPlaybackInfo().PlaybackStatus -eq "Paused" }
    $p.Refresh()
    $closing = [Diagnostics.Stopwatch]::StartNew()
    Write-Host "Closing PID $($p.Id), HWND $($p.MainWindowHandle), title $($p.MainWindowTitle)"
    if (!$p.CloseMainWindow()) { throw "Could not close probe window" }
    if (!$p.WaitForExit(5000)) {
        $p.Refresh()
        Get-Content "$root\stderr.log" -Tail 5
        throw "Timeout closing probe, HWND $($p.MainWindowHandle), responding $($p.Responding)"
    }
    $p.WaitForExit()
    Write-Host "Exited after $($closing.ElapsedMilliseconds) ms, code $($p.ExitCode)"
    if ($p.ExitCode -ne 0) {
        Get-Content "$root\stderr.log"
        throw "Unexpected probe exit code $($p.ExitCode)"
    }
    Wait-Check "session removed on exit" { !(Get-ProbeSession) }
    if (Select-String -Path "$root\stderr.log" -SimpleMatch "detach failed" -Quiet) { throw "SMTC detach failed" }
} finally {
    $env:LOCALAPPDATA = $oldLocal
    $env:WGPU_BACKEND = $oldBackend
    if ($p -and !$p.HasExited) {
        $p.Refresh()
        $null = $p.CloseMainWindow()
        if (!$p.WaitForExit(3000)) { $p.Kill(); $p.WaitForExit() }
    }
    if ((Split-Path $root -Leaf) -eq $name.Replace('.exe','.test') -and (Split-Path $root) -eq (Split-Path (Resolve-Path $ExePath))) {
        Remove-Item -LiteralPath $root -Recurse -Force
    }
}
