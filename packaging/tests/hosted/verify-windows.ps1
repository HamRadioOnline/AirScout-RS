[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$Asset,
    [Parameter(Mandatory)][string]$Version,
    [string]$UpgradeFixture
)

$ErrorActionPreference = 'Stop'
$Asset = (Resolve-Path -LiteralPath $Asset).ProviderPath
if ([IO.Path]::GetFileName($Asset) -cnotmatch '^AirScout-RS-(?<tag>.+)-(?<slug>windows-(?:x86_64|arm64|i686))\.(?<format>msi|zip)$') {
    throw 'Unexpected Windows asset name'
}
$slug = $Matches.slug
$tag = $Matches.tag
$format = $Matches.format
$machine = @{ 'windows-x86_64' = 0x8664; 'windows-arm64' = 0xaa64; 'windows-i686' = 0x14c }[$slug]
$tools = 'airscout', 'airscout-planeserver', 'airscout-cli', 'catcheck', 'elevation-tile-gen', 'maptile-gen', 'airscout-viewclient', 'rainscout'
if ([string]$env:WINDOWS_SIGNING -cnotin 'verified', 'missing', '') {
    throw 'Unexpected WINDOWS_SIGNING value'
}
$signed = $env:WINDOWS_SIGNING -ceq 'verified'
if (!$signed) { Write-Host 'Certum credentials unavailable; checking unsigned Windows package' }
$temp = [IO.Directory]::CreateTempSubdirectory('airscout-verify-')

function Assert-Signature($File) {
    if ($signed -and (Get-AuthenticodeSignature -FilePath $File).Status -ne 'Valid') {
        throw "Authenticode verification failed for $File"
    }
}

if (-not ('AirScout.NativeResources' -as [type])) {
    Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;

namespace AirScout {
    public static class NativeResources {
        [DllImport("kernel32.dll", CharSet = CharSet.Unicode)]
        private static extern IntPtr LoadLibraryEx(string path, IntPtr file, uint flags);
        [DllImport("kernel32.dll", CharSet = CharSet.Unicode)]
        private static extern IntPtr FindResource(IntPtr module, IntPtr name, IntPtr type);
        [DllImport("kernel32.dll")]
        private static extern bool FreeLibrary(IntPtr module);

        public static bool HasEmbeddedIcon(string path) {
            // Map the file as a resource image without running any code.
            IntPtr module = LoadLibraryEx(path, IntPtr.Zero, 0x22);
            if (module == IntPtr.Zero) return false;
            try {
                // Both GUI builds specify resource ID 1, type RT_GROUP_ICON (14).
                return FindResource(module, (IntPtr)1, (IntPtr)14) != IntPtr.Zero;
            } finally {
                FreeLibrary(module);
            }
        }
    }
}
'@
}

function Assert-Executables($BinDir) {
    foreach ($tool in $tools) {
        $file = Join-Path $BinDir "$tool.exe"
        Assert-Signature $file
        $reader = [IO.BinaryReader]::new([IO.File]::OpenRead($file))
        try {
            if ($reader.ReadUInt16() -ne 0x5a4d) { throw "Missing DOS header in $file" }
            $reader.BaseStream.Position = 0x3c
            $pe = $reader.ReadUInt32()
            $reader.BaseStream.Position = $pe
            if ($reader.ReadUInt32() -ne 0x4550 -or $reader.ReadUInt16() -ne $machine) {
                throw "Unexpected PE architecture in $file"
            }
            if ($tool -in 'airscout', 'airscout-planeserver' -and
                ![AirScout.NativeResources]::HasEmbeddedIcon($file)) {
                throw "Missing embedded GUI icon in $file"
            }
        } finally {
            $reader.Dispose()
        }
    }
    & python (Join-Path $PSScriptRoot 'smoke-stage.py') $BinDir $Version
    if ($LASTEXITCODE -ne 0) { throw "Packaged Windows command smoke failed in $BinDir" }
}


function Invoke-Msi($Operation, $Target, [string]$Properties = '', [switch]$AllowMissing) {
    $log = Join-Path $temp.FullName ("msi-" + [Guid]::NewGuid() + ".log")
    $args = "$Operation `"$Target`" $Properties /qn /norestart /l*v `"$log`""
    $process = Start-Process msiexec.exe -ArgumentList $args -PassThru
    if (!$process.WaitForExit(180000)) {
        $process.Kill()
        throw "Windows Installer timed out for $Operation"
    }
    if ($process.ExitCode -ne 0 -and !($AllowMissing -and $process.ExitCode -eq 1605)) {
        Get-Content -LiteralPath $log -Tail 45
        throw "Windows Installer returned $($process.ExitCode) for $Operation"
    }
}

function Get-ProductCode($ReleaseTag) {
    $bytes = [Text.Encoding]::UTF8.GetBytes("AirScout-RS MSI/$ReleaseTag/$slug")
    $hash = [Security.Cryptography.SHA256]::HashData($bytes)
    return [Guid]::new([byte[]]($hash[0..15])).ToString('B').ToUpperInvariant()
}

# Windows Installer reports per-user and per-machine products of this user.
$windowsInstaller = New-Object -ComObject WindowsInstaller.Installer
function Test-Product($Code) {
    return $windowsInstaller.ProductState($Code) -eq 5
}

# Per-user installs are the default. ALLUSERS=1 installs for all users.
$programFiles = if ($slug -eq 'windows-i686') { ${env:ProgramFiles(x86)} } else { $env:ProgramFiles }
$scopes = @{
    user = @{
        Properties = ''
        InstallDir = Join-Path $env:LOCALAPPDATA 'Programs\AirScout-RS'
        Environment = 'User'
        StartMenu = Join-Path ([Environment]::GetFolderPath('Programs')) 'AirScout-RS.lnk'
        Desktop = Join-Path ([Environment]::GetFolderPath('DesktopDirectory')) 'AirScout-RS.lnk'
    }
    machine = @{
        Properties = 'ALLUSERS=1'
        InstallDir = Join-Path $programFiles 'AirScout-RS'
        Environment = 'Machine'
        StartMenu = Join-Path ([Environment]::GetFolderPath('CommonPrograms')) 'AirScout-RS.lnk'
        Desktop = Join-Path ([Environment]::GetFolderPath('CommonDesktopDirectory')) 'AirScout-RS.lnk'
    }
}

function Test-PathEntry($Scope) {
    $value = [Environment]::GetEnvironmentVariable('Path', $Scope.Environment)
    if (!$value) { return $false }
    return @($value.Split(';') | Where-Object { $_.TrimEnd('\') -eq $Scope.InstallDir.TrimEnd('\') }).Count -gt 0
}

function Assert-Installed($Scope, [switch]$Minimal) {
    if (!(Test-Path -LiteralPath (Join-Path $Scope.InstallDir 'airscout.exe') -PathType Leaf)) {
        throw "MSI did not install into $($Scope.InstallDir)"
    }
    $extras = (Test-PathEntry $Scope), (Test-Path -LiteralPath $Scope.StartMenu -PathType Leaf),
        (Test-Path -LiteralPath $Scope.Desktop -PathType Leaf)
    if ($Minimal) {
        if ($extras -contains $true) { throw 'MSI installed a deselected PATH entry or shortcut' }
        return
    }
    if ($extras -contains $false) { throw 'MSI failed to add the PATH entry, Start Menu or desktop shortcut' }
    # PATH changes are visible to new processes after refresh.
    $previousPath = $env:Path
    try {
        $env:Path = [Environment]::GetEnvironmentVariable('Path', $Scope.Environment)
        $resolved = Get-Command 'airscout.exe' -CommandType Application
        if ($resolved.Source -ne (Join-Path $Scope.InstallDir 'airscout.exe')) {
            throw "$($Scope.Environment) PATH does not resolve the installed executable"
        }
    } finally {
        $env:Path = $previousPath
    }
    Assert-Executables $Scope.InstallDir
}

function Assert-Removed($Scope, $Code) {
    if ((Test-Product $Code) -or (Test-PathEntry $Scope) -or (Test-Path -LiteralPath $Scope.StartMenu) -or
        (Test-Path -LiteralPath $Scope.Desktop) -or (Test-Path (Join-Path $Scope.InstallDir 'airscout.exe'))) {
        throw 'MSI uninstall left the product, executable, PATH entry or a shortcut in place'
    }
}

try {
    if ($format -eq 'zip') {
        Expand-Archive -LiteralPath $Asset -DestinationPath $temp.FullName
        Assert-Executables (Join-Path $temp.FullName ([IO.Path]::GetFileNameWithoutExtension($Asset)))
        return
    }

    Assert-Signature $Asset
    $candidate = Get-ProductCode $tag
    $toClean = [Collections.Generic.List[string]]::new()
    $toClean.Add($candidate)
    try {
        if ($UpgradeFixture) {
            $UpgradeFixture = (Resolve-Path -LiteralPath $UpgradeFixture).ProviderPath
            $betaTag = "beta-v$Version-smoke"
            $finalTag = "v$Version"
            $beta = Get-ProductCode $betaTag
            $final = Get-ProductCode $finalTag
            if ($tag -ceq $finalTag) {
                $betaAsset = $UpgradeFixture
                $finalAsset = $Asset
                $toClean.Add($beta)
            } elseif ($tag -ceq $betaTag -or $tag.StartsWith("beta-v$Version-")) {
                $beta = $candidate
                $betaAsset = $Asset
                $finalAsset = $UpgradeFixture
                $toClean.Add($final)
            } else {
                throw 'Upgrade requires a beta or stable candidate'
            }
            Invoke-Msi '/i' $betaAsset
            if (!(Test-Product $beta)) { throw 'The beta product did not register' }
            Invoke-Msi '/i' $finalAsset
            if ((Test-Product $beta) -or !(Test-Product $final)) {
                throw 'The final MSI did not replace the beta at the same version'
            }
            Assert-Installed $scopes.user
            Invoke-Msi '/x' $final
            Assert-Removed $scopes.user $final
        }

        foreach ($name in 'user', 'machine') {
            $scope = $scopes[$name]
            Invoke-Msi '/i' $Asset $scope.Properties
            if (!(Test-Product $candidate)) { throw "The $name install did not register the product" }
            Assert-Installed $scope
            Invoke-Msi '/x' $candidate
            Assert-Removed $scope $candidate
        }

        # The shortcuts and the PATH entry are optional features.
        Invoke-Msi '/i' $Asset 'ADDLOCAL=AirScoutRS'
        Assert-Installed $scopes.user -Minimal
        Invoke-Msi '/x' $candidate
        Assert-Removed $scopes.user $candidate
    } finally {
        foreach ($code in $toClean) {
            if (Test-Product $code) { Invoke-Msi '/x' $code -AllowMissing }
        }
    }
} finally {
    $temp.Delete($true)
}
