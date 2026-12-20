[CmdletBinding()]
param(
    [Parameter(Mandatory)] [string] $Binary,
    [Parameter(Mandatory)] [string] $OutputDirectory
)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
New-Item -ItemType Directory -Force -Path $OutputDirectory | Out-Null
$archive = Join-Path $OutputDirectory 'lattice-windows-x64.zip'
$files = @($Binary, (Join-Path $root 'LICENSE'), (Join-Path $root 'CHANGELOG.md'))
Compress-Archive -LiteralPath $files -DestinationPath $archive -Force
(Get-FileHash -LiteralPath $archive -Algorithm SHA256).Hash |
    Set-Content -LiteralPath "$archive.sha256" -Encoding ascii
