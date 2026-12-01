[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$StageDir,
    [Parameter(Mandatory)][string]$Tag,
    [Parameter(Mandatory)][ValidateSet('x64', 'arm64', 'x86')][string]$Architecture,
    [Parameter(Mandatory)][string]$OutputDir
)

$ErrorActionPreference = 'Stop'
$StageDir = (Resolve-Path -LiteralPath $StageDir).ProviderPath
$stage = Get-Content -LiteralPath (Join-Path $StageDir 'stage.json') -Raw | ConvertFrom-Json
$slug = @{ x64 = 'windows-x86_64'; arm64 = 'windows-arm64'; x86 = 'windows-i686' }[$Architecture]
$target = @{ x64 = 'x86_64'; arm64 = 'aarch64'; x86 = 'i686' }[$Architecture] + '-pc-windows-msvc'
if ($stage.slug -cne $slug -or $stage.target -cne $target) {
    throw "Stage must contain $target ($slug) binaries."
}
$displayPattern = '(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]{0,2})\.(00[1-9]|0[1-9][0-9]|[1-9][0-9]{2})'
$tagPattern = '^(?:v(?<version>' + $displayPattern + ')|(?:alpha|beta)-v(?<version>' + $displayPattern + ')-[A-Za-z0-9.]+)$'
if ($Tag -cnotmatch $tagPattern -or
    $Matches.version -cne $stage.version) {
    throw 'Tag must match the staged version.'
}
if ($stage.version -cnotmatch ('^' + $displayPattern + '$')) {
    throw "Version $($stage.version) does not fit an MSI ProductVersion"
}
$u1 = [int]$Matches[1]; $u2 = [int]$Matches[2]; $u3 = [int]$Matches[3]
$u4 = [int]$Matches[4]; $ppp = [int]$Matches[5]
# MSI ProductVersion = U1.U2.U3.(U4*1000+PPP); the fourth field is a 16-bit value.
$msiBuild = $u4 * 1000 + $ppp
if ($u1 -gt 255 -or $u2 -gt 255 -or $u3 -gt 65535 -or $msiBuild -gt 65535) {
    throw "Version $($stage.version) does not fit an MSI ProductVersion"
}
$productVersion = "$u1.$u2.$u3.$msiBuild"

# Keep the MSI product identity stable for rebuilds of the same tag and architecture.
$identity = [Text.Encoding]::UTF8.GetBytes("AirScout-RS MSI/${Tag}/$slug")
$digest = [Security.Cryptography.SHA256]::HashData($identity)
$productCode = [Guid]::new([byte[]]($digest[0..15])).ToString('B').ToUpperInvariant()

$iconFile = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..\icons\AirScout-RS.ico')).ProviderPath

# The license page of the installer shows the staged LICENSE as RTF.
function ConvertTo-Rtf([string]$Text) {
    $body = [Text.StringBuilder]::new()
    foreach ($char in $Text.Replace("`r`n", "`n").ToCharArray()) {
        switch ($char) {
            '\' { [void]$body.Append('\\') }
            '{' { [void]$body.Append('\{') }
            '}' { [void]$body.Append('\}') }
            "`n" { [void]$body.Append("\par`n") }
            default {
                if ([int]$char -lt 128) { [void]$body.Append($char) }
                else { [void]$body.Append("\u$([int16][int]$char)?") }
            }
        }
    }
    return "{\rtf1\ansi\deff0{\fonttbl{\f0\fmodern Consolas;}}\f0\fs16`n$body}`n"
}

$output = New-Item -ItemType Directory -Path $OutputDir -Force
$asset = Join-Path $output.FullName "AirScout-RS-$Tag-$slug.msi"
$work = [IO.Directory]::CreateTempSubdirectory('airscout-msi-')
try {
    $licenseRtf = Join-Path $work.FullName 'License.rtf'
    $license = Get-Content -LiteralPath (Join-Path $StageDir 'LICENSE') -Raw
    [IO.File]::WriteAllText($licenseRtf, (ConvertTo-Rtf $license), [Text.Encoding]::ASCII)

    # CI passes the pinned UI extension DLL; a local WiX finds its cached copy by name.
    $uiExtension = if ($env:WIX_UI_EXT) { $env:WIX_UI_EXT } else { 'WixToolset.UI.wixext' }
    $wix = if ($env:WIX_EXE) { $env:WIX_EXE } else { 'wix' }
    & $wix build -arch $Architecture -ext $uiExtension -define "StageDir=$StageDir" `
        -define "ProductVersion=$productVersion" -define "ProductCode=$productCode" `
        -define "IconFile=$iconFile" -define "LicenseRtf=$licenseRtf" `
        -pdbtype none -out $asset (Join-Path $PSScriptRoot 'AirScoutRS.wxs')
    if ($LASTEXITCODE -ne 0 -or !(Test-Path -LiteralPath $asset -PathType Leaf)) {
        throw "WiX failed to build $asset (exit code $LASTEXITCODE)."
    }
} finally {
    $work.Delete($true)
}
