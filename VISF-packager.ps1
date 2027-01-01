# VISF packager.
#   Full:      .\VISF-packager.ps1 --label <label> --version <version> [--no-deploy]
#              tests, release build, dist folder + zip, then deploys DLLs and the climax folder.
#   DLLs only: .\VISF-packager.ps1 --deploy-dll-only   (or -DeployDLLOnly)
#              release build and copy the nine DLLs to the game. No tests, dist, label or version.
#   Suspect:   add --suspect (or -Suspect) to either form to deploy to %LOCALAPPDATA%\Suspect\mods
#              instead of VODKA. The first time, VODKA's .ini files are copied to %LOCALAPPDATA%\Suspect
#              (existing ones are never overwritten).
# Named only (-Label x) or --label x; nothing binds by position.
[CmdletBinding(PositionalBinding = $false)]
param(
    [string]$Label,
    [string]$Version,
    # Game mods folder (holds bbc_mods.dll); VISF data goes in its mods\intimacy subfolder.
    [string]$GameMods = 'D:\Games\GTA.6.Recomp-InsaneRamZes\vodka-win64\mods',
    [switch]$NoDeploy,
    [switch]$DeployDLLOnly,
    [switch]$distribute,
    [switch]$Suspect,
    [Parameter(ValueFromRemainingArguments = $true)]
    [string[]]$ExtraArgs
)

# The checkout this script is in (the main one, or a git worktree of it).
$path = $PSScriptRoot

# Built DLL name -> where cargo puts it.
$dlls = [ordered]@{
    'bbc_mods.dll'  = "$path\payload\target\release\bbc_mods.dll"
    'xinput1_4.dll' = "$path\loader\target\release\xinput1_4.dll"
    'vi_body.dll'   = "$path\mods\vi-body\target\release\vi_body.dll"
    'car_wardrobe.dll' = "$path\mods\car-wardrobe\target\release\car_wardrobe.dll"
    # Fork add-on (LT+Y Knock Down, testing); delete it from the game's mods\ to remove it.
    'ragdoll.dll'   = "$path\mods\ragdoll\target\release\ragdoll.dll"
    # Split out of intimacy (Bystanders Notice Nudity); settings in witness.ini beside mods.ini.
    'witness.dll'   = "$path\mods\witness\target\release\witness.dll"
    # Split out of intimacy (Sex Crowd); settings in sex-crowd.ini beside mods.ini.
    'sex_crowd.dll' = "$path\mods\sex-crowd\target\release\sex_crowd.dll"
    # Split out of intimacy (Cash Menu); settings in cash-menu.ini, buttons in intimacy-keys.ini.
    'cash_menu.dll' = "$path\mods\cash-menu\target\release\cash_menu.dll"
    # Lucia Shift (send Lucia to work a club shift); settings in lucia-shift.ini, buttons in intimacy-keys.ini.
    'lucia_shift.dll' = "$path\mods\lucia-shift\target\release\lucia_shift.dll"
    # Home Invasions (break into the homes of VI Interiors; needs VI Interiors); settings in home-invasions.ini.
    'home_invasions.dll' = "$path\mods\home-invasions\target\release\home_invasions.dll"
    # Ransom (take someone hostage at gunpoint); settings in ransom.ini, buttons in intimacy-keys.ini.
    'ransom.dll' = "$path\mods\ransom\target\release\ransom.dll"
}

for ($i = 0; $i -lt $ExtraArgs.Count; $i++) {
    switch ($ExtraArgs[$i]) {
        '--label' { if ($i + 1 -lt $ExtraArgs.Count) { $Label = $ExtraArgs[++$i] } }
        '--version' { if ($i + 1 -lt $ExtraArgs.Count) { $Version = $ExtraArgs[++$i] } }
        '--no-deploy' { $NoDeploy = $true }
        '--deploy-dll-only' { $DeployDLLOnly = $true }
        '--suspect' { $Suspect = $true }
        default { Write-Error "unknown argument: $($ExtraArgs[$i])"; exit 1 }
    }
}

# Suspect's launcher loads mods from %LOCALAPPDATA%\Suspect\mods; the .ini files go one folder up.
$vodkaRoot = 'D:\Games\GTA.6.Recomp-InsaneRamZes\vodka-win64'
if ($Suspect) { $GameMods = Join-Path $env:LOCALAPPDATA 'Suspect\mods' }

# Copies VODKA's settings (.ini beside vodka.exe) to Suspect's root, skipping any already there.
function Seed-SuspectIni {
    if (-not $Suspect) { return }
    $root = Split-Path $GameMods -Parent
    foreach ($ini in Get-ChildItem $vodkaRoot -Filter '*.ini' -File) {
        $target = Join-Path $root $ini.Name
        if (-not (Test-Path $target)) {
            Copy-Item $ini.FullName $target
            Write-Host "seeded $target"
        }
    }
}

# Copy a folder's contents (not the folder itself, which would nest it on a re-run).
function Copy-Folder([string]$From, [string]$To) {
    New-Item -ItemType Directory -Force $To | Out-Null
    Copy-Item "$From\*" $To -Recurse -Force
}

function Invoke-Cargo([string[]]$CargoArgs) {
    & cargo @CargoArgs
    if ($LASTEXITCODE -ne 0) { Write-Error "cargo $($CargoArgs -join ' ') failed"; exit 1 }
}

function Build-Release {
    Invoke-Cargo @('build', '--release', '--manifest-path', "$path\loader\Cargo.toml")
    Invoke-Cargo @('build', '--release', '--manifest-path', "$path\payload\Cargo.toml")
    Invoke-Cargo @('build', '--release', '--manifest-path', "$path\mods\vi-body\Cargo.toml")
    Invoke-Cargo @('build', '--release', '--manifest-path', "$path\mods\car-wardrobe\Cargo.toml")
    Invoke-Cargo @('build', '--release', '--manifest-path', "$path\mods\ragdoll\Cargo.toml")
    Invoke-Cargo @('build', '--release', '--manifest-path', "$path\mods\witness\Cargo.toml")
    Invoke-Cargo @('build', '--release', '--manifest-path', "$path\mods\sex-crowd\Cargo.toml")
    Invoke-Cargo @('build', '--release', '--manifest-path', "$path\mods\cash-menu\Cargo.toml")
    Invoke-Cargo @('build', '--release', '--manifest-path', "$path\mods\lucia-shift\Cargo.toml")
    Invoke-Cargo @('build', '--release', '--manifest-path', "$path\mods\home-invasions\Cargo.toml")
    Invoke-Cargo @('build', '--release', '--manifest-path', "$path\mods\ransom\Cargo.toml")
}

# Copies each DLL from $SourceDir (or from its cargo output when $SourceDir is empty) to the game,
# keeping the old one as .bak.
function Deploy-DLLs([string]$SourceDir) {
    foreach ($dll in $dlls.Keys) {
        $from = if ($SourceDir) { Join-Path $SourceDir $dll } else { $dlls[$dll] }
        $target = Join-Path $GameMods $dll
        try {
            if (Test-Path $target) { Copy-Item $target "$target.bak" -Force -ErrorAction Stop }
            Copy-Item $from $target -Force -ErrorAction Stop
            Write-Host "deployed $target"
        } catch {
            Write-Error "could not copy $dll (is the game running?): $_"
            exit 1
        }
    }
}

function Distribute([string]$SourceDir) {
    Copy-Folder $SourceDir $GameMods
    Write-Host "distributed $SourceDir to $GameMods"
}

if ($DeployDLLOnly) {
    Build-Release
    Deploy-DLLs ''
    Seed-SuspectIni
    exit 0
}

if ([string]::IsNullOrWhiteSpace($Label) -or [string]::IsNullOrWhiteSpace($Version)) {
    Write-Error "Usage: .\VISF-packager.ps1 --label <label> --version <version> [--no-deploy]  |  .\VISF-packager.ps1 --deploy-dll-only"
    exit 1
}

Invoke-Cargo @('test', '--lib', '--manifest-path', "$path\mods\intimacy\Cargo.toml")
Invoke-Cargo @('test', '--lib', '--manifest-path', "$path\mods\vi-body\Cargo.toml")
Invoke-Cargo @('test', '--lib', '--manifest-path', "$path\mods\ragdoll\Cargo.toml")
Invoke-Cargo @('test', '--lib', '--manifest-path', "$path\mods\addon-sdk\Cargo.toml")
Invoke-Cargo @('test', '--lib', '--manifest-path', "$path\mods\witness\Cargo.toml")
Invoke-Cargo @('test', '--lib', '--manifest-path', "$path\mods\sex-crowd\Cargo.toml")
Invoke-Cargo @('test', '--lib', '--manifest-path', "$path\mods\cash-menu\Cargo.toml")
Invoke-Cargo @('test', '--lib', '--manifest-path', "$path\mods\lucia-shift\Cargo.toml")
Invoke-Cargo @('test', '--lib', '--manifest-path', "$path\mods\home-invasions\Cargo.toml")
Invoke-Cargo @('test', '--lib', '--manifest-path', "$path\mods\ransom\Cargo.toml")
Invoke-Cargo @('clippy', '--manifest-path', "$path\payload\Cargo.toml")
Build-Release

$dist = "$path\dist\windows\VISF-$Version-$Label"
New-Item -ItemType Directory -Force "$dist\mods\intimacy" | Out-Null
foreach ($dll in $dlls.Keys) { Copy-Item $dlls[$dll] $dist -Force }
Copy-Folder "$path\packs" "$dist\mods\intimacy\packs"
# Climax clips + OCum assets (climax\ocum\*.bin): OCum does not start without them.
Copy-Folder "$path\mods\intimacy\climax" "$dist\mods\intimacy\climax"
Compress-Archive -Path "$dist\*" -DestinationPath "$dist.zip" -Force
Write-Host "packaged $dist.zip"

if ($NoDeploy) { exit 0 }

# Deploy: the DLLs (old ones kept as .bak) and the climax folder.
Deploy-DLLs $dist
$gameClimax = Join-Path $GameMods 'mods\intimacy\climax'
Copy-Folder "$path\mods\intimacy\climax" $gameClimax
Write-Host "deployed $gameClimax"
Seed-SuspectIni
if ($distribute) { Distribute $dist }
