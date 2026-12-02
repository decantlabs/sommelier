<#
.SYNOPSIS
Starts the sommelier hub and, optionally, the tunnel command in front of it. Ctrl+C stops both.

.DESCRIPTION
Uses target\release\sommelier.exe when it exists, else target\debug\sommelier.exe, else a
sommelier on the PATH. The hub keeps its log (bus.jsonl) and its tokens (tokens.json)
in the data folder, by default %LOCALAPPDATA%\sommelier. The tunnel command comes from
-TunnelCommand or SOMMELIER_TUNNEL_CMD (for example `cloudflared tunnel run sommelier` or
`ngrok http 7300`); its output goes to tunnel.log in the same folder. Without one the hub
starts alone, for example behind a reverse proxy that runs as its own service. The process ids are written to hub.pids so that
scripts\stop-hub.ps1 can stop a hub started from another window.

.EXAMPLE
powershell -ExecutionPolicy Bypass -File scripts\start-hub.ps1

.EXAMPLE
powershell -ExecutionPolicy Bypass -File scripts\start-hub.ps1 -TunnelCommand 'cloudflared tunnel run sommelier'
#>
[CmdletBinding()]
param(
    [string]$Data = (Join-Path $env:LOCALAPPDATA 'sommelier'),
    [string]$Listen = '127.0.0.1:7300',
    [string]$TunnelCommand = $env:SOMMELIER_TUNNEL_CMD,
    [string]$PublicUrl = $env:SOMMELIER_PUBLIC_URL,
    [switch]$NoTunnel
)

$ErrorActionPreference = 'Stop'
if (-not $PublicUrl) { throw 'no public address: set SOMMELIER_PUBLIC_URL (for example wss://hub.example.com) or pass -PublicUrl' }
$root = Split-Path -Parent $PSScriptRoot

function Find-Sommelier {
    foreach ($profileName in 'release', 'debug') {
        $p = Join-Path $root "target\$profileName\sommelier.exe"
        if (Test-Path $p) { return $p }
    }
    $cmd = Get-Command sommelier -ErrorAction SilentlyContinue
    if ($cmd) { return $cmd.Source }
    throw "no sommelier.exe found under $root\target or on the PATH. Build it first: cargo build --release -j 4"
}

# Splits the tunnel command into the program (the first word) and its arguments (the rest, as written).
function Split-TunnelCommand([string]$Line) {
    $line = $Line.Trim()
    $cut = $line.IndexOf(' ')
    $name = if ($cut -lt 0) { $line } else { $line.Substring(0, $cut) }
    $rest = if ($cut -lt 0) { '' } else { $line.Substring($cut + 1).Trim() }
    $cmd = Get-Command $name -ErrorAction SilentlyContinue
    if (-not $cmd) { throw "tunnel program '$name' not found on the PATH. Fix -TunnelCommand / SOMMELIER_TUNNEL_CMD, or use -NoTunnel." }
    return @($cmd.Source, $rest)
}

function Test-Listening([string]$HostName, [int]$Port) {
    $c = New-Object System.Net.Sockets.TcpClient
    try { $c.Connect($HostName, $Port); return $true } catch { return $false } finally { $c.Close() }
}

$exe = Find-Sommelier
$cut = $Listen.LastIndexOf(':')
$listenHost = $Listen.Substring(0, $cut)
$listenPort = [int]$Listen.Substring($cut + 1)
if ($listenHost -eq '0.0.0.0') { $listenHost = '127.0.0.1' }

if (Test-Listening $listenHost $listenPort) {
    throw "something already listens on $Listen. Is a hub running? Stop it with scripts\stop-hub.ps1"
}

New-Item -ItemType Directory -Force -Path $Data | Out-Null
$pidFile = Join-Path $Data 'hub.pids'
$tunnelLog = Join-Path $Data 'tunnel.log'

Write-Host "binary: $exe"
$hub = Start-Process -FilePath $exe -ArgumentList @('serve', '--listen', $Listen, '--data', "`"$Data`"") -NoNewWindow -PassThru
$null = $hub.Handle  # keeps the exit code readable after the process ends

$up = $false
for ($i = 0; $i -lt 50; $i++) {
    if ($hub.HasExited) { throw "the hub exited at once with code $($hub.ExitCode), see the lines above" }
    if (Test-Listening $listenHost $listenPort) { $up = $true; break }
    Start-Sleep -Milliseconds 200
}
if (-not $up) {
    Stop-Process -Id $hub.Id -Force -ErrorAction SilentlyContinue
    throw "the hub did not open $Listen within 10 s"
}

$tun = $null
if (-not $NoTunnel -and $TunnelCommand) {
    $tunnelExe, $tunnelArgs = Split-TunnelCommand $TunnelCommand
    $startArgs = @{ FilePath = $tunnelExe; NoNewWindow = $true; PassThru = $true; RedirectStandardError = $tunnelLog }
    if ($tunnelArgs) { $startArgs.ArgumentList = $tunnelArgs }
    $tun = Start-Process @startArgs
    $null = $tun.Handle
}

$pids = @{
    hub = $hub.Id
    tunnel = $(if ($tun) { $tun.Id } else { $null })
    tunnel_name = $(if ($tun) { $tun.ProcessName } else { $null })
    data = $Data
}
$pids | ConvertTo-Json | Set-Content -Path $pidFile -Encoding UTF8

$members = @(& $exe token list --data $Data).Count

Write-Host ''
Write-Host "hub        ws://$Listen (data in $Data)"
if ($tun) {
    Write-Host "tunnel     $TunnelCommand (output in $tunnelLog)"
} else {
    Write-Host 'tunnel     none started; the hub is reachable from elsewhere only through a proxy you run yourself'
}
Write-Host "hand out   $PublicUrl" -ForegroundColor Green
Write-Host "members    $members token(s). Add one: & `"$exe`" token add NAME --data `"$Data`""
Write-Host 'stop       Ctrl+C here, or scripts\stop-hub.ps1 from another window'
Write-Host ''

try {
    while ($true) {
        if ($hub.HasExited) {
            Write-Warning "the hub exited with code $($hub.ExitCode)"
            break
        }
        if ($tun -and $tun.HasExited) {
            Write-Warning "the tunnel exited with code $($tun.ExitCode), see $tunnelLog"
            break
        }
        Start-Sleep -Seconds 1
    }
} finally {
    foreach ($p in @($tun, $hub)) {
        if ($p -and -not $p.HasExited) {
            Stop-Process -Id $p.Id -Force -ErrorAction SilentlyContinue
        }
    }
    Remove-Item -Path $pidFile -ErrorAction SilentlyContinue
    Write-Host 'hub and tunnel stopped'
}
