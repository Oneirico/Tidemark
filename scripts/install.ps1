# Install a released tidemark.exe on Windows, refused unless its SHA-256 is
# the one action.yml records at that release's tag (#45): scripts/install.sh
# for PowerShell. Download this file from a tag, read it, then run it:
#
#   powershell -ExecutionPolicy Bypass -File install.ps1 -Version X.Y.Z [-Dir DIR]
#
# -Version is required: an adopter pins a release, so there is no "latest".
# -Dir defaults to %LOCALAPPDATA%\Programs\tidemark; it is not added to PATH
# for you. Nothing is run but the binary's --version, after its checksum
# matched. A release has a Windows binary from the first one cut after #45.
param(
    [Parameter(Mandatory = $true)][string]$Version,
    [string]$Dir = (Join-Path $env:LOCALAPPDATA 'Programs\tidemark')
)
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'

$repository = 'Oneirico/Tidemark'
$target = 'x86_64-pc-windows-msvc'
$asset = "tidemark-$target.exe"

function Fail([string]$why) {
    [Console]::Error.WriteLine("install.ps1: $why")
    exit 2
}

$Version = $Version -replace '^v', ''
if ($Version -notmatch '^\d+\.\d+\.\d+(-rc\.\d+)?$') { Fail 'say which release: -Version X.Y.Z' }
if ($env:PROCESSOR_ARCHITECTURE -ne 'AMD64') { Fail "no released binary for $($env:PROCESSOR_ARCHITECTURE): build it from source (docs/adopting.md section 0)" }
[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12

$tmp = Join-Path ([IO.Path]::GetTempPath()) ("tidemark-install-" + [guid]::NewGuid())
New-Item -ItemType Directory -Path $tmp | Out-Null
try {
    $yml = Join-Path $tmp 'action.yml'
    try { Invoke-WebRequest -UseBasicParsing -Uri "https://raw.githubusercontent.com/$repository/v$Version/action.yml" -OutFile $yml }
    catch { Fail "could not download action.yml at v${Version}: $_" }
    $line = Select-String -Path $yml -Pattern "([0-9a-f]{64})  $([regex]::Escape($asset))$" | Select-Object -First 1
    if (-not $line) { Fail "action.yml at v$Version records no ${asset}: that release has no Windows binary" }
    $want = $line.Matches[0].Groups[1].Value

    $exe = Join-Path $tmp $asset
    try { Invoke-WebRequest -UseBasicParsing -Uri "https://github.com/$repository/releases/download/v$Version/$asset" -OutFile $exe }
    catch { Fail "could not download $asset v${Version}: $_" }
    $got = (Get-FileHash -Algorithm SHA256 -Path $exe).Hash.ToLowerInvariant()
    if ($got -ne $want) { Fail "checksum mismatch for $asset v$Version (got $got, action.yml at the tag says $want): refusing it" }

    $ran = (& $exe --version | Out-String).Trim()
    # A candidate's binaries are the release's (ADR-0008): v1.2.3-rc.1's say 1.2.3.
    if ($ran -ne ($Version -replace '-rc\.\d+$', '')) { Fail "the binary says it is $ran, not $Version" }

    New-Item -ItemType Directory -Force -Path $Dir | Out-Null
    Move-Item -Force -Path $exe -Destination (Join-Path $Dir 'tidemark.exe')
    Write-Output "tidemark $Version installed at $(Join-Path $Dir 'tidemark.exe') (SHA-256 $got)"
    if (-not (($env:PATH -split ';') -contains $Dir)) { Write-Output "note: $Dir is not on your PATH" }
}
finally {
    Remove-Item -Recurse -Force -Path $tmp -ErrorAction SilentlyContinue
}
