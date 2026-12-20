[CmdletBinding()]
param(
    [Parameter(Mandatory)]
    [ValidatePattern('^v[0-9]+\.[0-9]+\.[0-9]+$')]
    [string] $Version,
    [string] $InstallDirectory = (Join-Path $env:LOCALAPPDATA 'Lattice\bin'),
    [string] $AssetDirectory,
    [switch] $NoPathUpdate
)

$ErrorActionPreference = 'Stop'
if ($env:OS -ne 'Windows_NT' -or
    [System.Runtime.InteropServices.RuntimeInformation]::OSArchitecture -ne 'X64') {
    throw 'This installer requires Windows x64.'
}

$asset = 'lattice-windows-x64.zip'
$temp = Join-Path ([System.IO.Path]::GetTempPath()) ("lattice-install-" + [guid]::NewGuid())
New-Item -ItemType Directory -Path $temp | Out-Null
try {
    if ($AssetDirectory) {
        $archive = Join-Path $AssetDirectory $asset
        $checksum = Join-Path $AssetDirectory "$asset.sha256"
    } else {
        $release = "https://github.com/0xPolybit/lattice/releases/download/$Version"
        $archive = Join-Path $temp $asset
        $checksum = Join-Path $temp "$asset.sha256"
        Invoke-WebRequest -UseBasicParsing -Uri "$release/$asset" -OutFile $archive
        Invoke-WebRequest -UseBasicParsing -Uri "$release/$asset.sha256" -OutFile $checksum
    }
    $expected = (Get-Content -LiteralPath $checksum -Raw).Trim()
    $actual = (Get-FileHash -LiteralPath $archive -Algorithm SHA256).Hash
    if ($expected -cnotmatch '^[0-9a-fA-F]{64}$' -or $actual -ne $expected) {
        throw 'The download checksum did not match. No executable was installed.'
    }

    $expanded = Join-Path $temp 'expanded'
    Expand-Archive -LiteralPath $archive -DestinationPath $expanded
    $binary = Join-Path $expanded 'lattice.exe'
    $installedVersion = & $binary --version
    if ($LASTEXITCODE -ne 0 -or $installedVersion -ne "lattice $($Version.Substring(1))") {
        throw "The executable did not report the expected version $Version."
    }

    $InstallDirectory = [System.IO.Path]::GetFullPath($InstallDirectory)
    New-Item -ItemType Directory -Force -Path $InstallDirectory | Out-Null
    Copy-Item -LiteralPath @($binary, (Join-Path $expanded 'LICENSE'), (Join-Path $expanded 'CHANGELOG.md')) -Destination $InstallDirectory -Force
    if (-not $NoPathUpdate) {
        $userPath = [Environment]::GetEnvironmentVariable('Path', 'User')
        if (($userPath -split ';') -notcontains $InstallDirectory) {
            $newPath = (@($InstallDirectory, $userPath) | Where-Object { $_ }) -join ';'
            [Environment]::SetEnvironmentVariable('Path', $newPath, 'User')
        }
        $env:Path = "$InstallDirectory;$env:Path"
    }
    Write-Output "Installed $installedVersion in $InstallDirectory"
} finally {
    $resolvedTemp = (Resolve-Path -LiteralPath $temp).ProviderPath
    if ($resolvedTemp -eq $temp) {
        Remove-Item -LiteralPath $resolvedTemp -Recurse -Force
    }
}
