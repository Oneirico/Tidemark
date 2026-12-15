# scripts/install.ps1 (#45), run by ci.yml's windows job with the downloads
# stubbed: a function named Invoke-WebRequest outranks the cmdlet in the
# script's scope. The binary is the tidemark.exe the job just built.
#
#   pwsh test/install-ps1.ps1 <path to tidemark.exe>
param([Parameter(Mandatory = $true)][string]$Exe)
$ErrorActionPreference = 'Stop'

$script = Join-Path $PSScriptRoot '..\scripts\install.ps1'
$asset = 'tidemark-x86_64-pc-windows-msvc.exe'
$version = (& $Exe --version | Out-String).Trim()
$stub = Join-Path ([IO.Path]::GetTempPath()) ("install-ps1-" + [guid]::NewGuid())
New-Item -ItemType Directory -Path $stub | Out-Null

function Invoke-WebRequest {
    param([string]$Uri, [string]$OutFile, [switch]$UseBasicParsing)
    Add-Content -Path (Join-Path $stub 'log') -Value $Uri
    switch -Regex ($Uri) {
        '^https://raw\.githubusercontent\.com/Oneirico/Tidemark/v[0-9.]+(-rc\.[0-9]+)?/action\.yml$' { Copy-Item (Join-Path $stub 'action.yml') $OutFile }
        '^https://github\.com/Oneirico/Tidemark/releases/download/v[0-9.]+(-rc\.[0-9]+)?/' { Copy-Item (Join-Path $stub 'asset') $OutFile }
        default { throw "unexpected URL $Uri" }
    }
}

function Install([string]$sum, [string]$dir, [string]$as = $version) {
    Set-Content -Path (Join-Path $stub 'action.yml') -Value "        TIDEMARK_SHA256: |`n          $sum  $asset"
    & $script -Version $as -Dir $dir | Out-Host
    return $LASTEXITCODE
}

Copy-Item $Exe (Join-Path $stub 'asset')
$good = (Get-FileHash -Algorithm SHA256 -Path $Exe).Hash.ToLowerInvariant()

$dir = Join-Path $stub 'ok'
$code = Install $good $dir
if ($code -ne 0 -or -not (Test-Path (Join-Path $dir 'tidemark.exe'))) { throw "a matching binary was not installed ($code)" }

$dir = Join-Path $stub 'candidate'
$code = Install $good $dir "$version-rc.1"
if ($code -ne 0 -or -not (Test-Path (Join-Path $dir 'tidemark.exe'))) { throw "a candidate's binary was not installed ($code)" }

$dir = Join-Path $stub 'refused'
$code = Install ('0' * 64) $dir
if ($code -ne 2 -or (Test-Path (Join-Path $dir 'tidemark.exe'))) { throw "a binary with another SHA-256 was not refused ($code)" }

Write-Output "install.ps1: installs a matching binary and a candidate, refuses another"
Remove-Item -Recurse -Force $stub
# The refusal above leaves its exit code behind, and the shell that ran this would report it.
exit 0
