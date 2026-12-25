# Named only (-Label x) or --label x; nothing binds by position.
[CmdletBinding(PositionalBinding = $false)]
param(
    [string]$Label,
    [string]$Version,
    # Game mods folder (holds bbc_mods.dll); VISF data goes in its mods\intimacy subfolder.
    [string]$GameMods = 'D:\Games\GTA.6.Recomp-InsaneRamZes\vodka-win64\mods',
    [switch]$NoDeploy,
    [Parameter(ValueFromRemainingArguments = $true)]
    [string[]]$ExtraArgs
)

for ($i = 0; $i -lt $ExtraArgs.Count; $i++) {
    switch ($ExtraArgs[$i]) {
        '--label' {
            if ($i + 1 -lt $ExtraArgs.Count) { $Label = $ExtraArgs[++$i] }
        }
        '--version' {
            if ($i + 1 -lt $ExtraArgs.Count) { $Version = $ExtraArgs[++$i] }
        }
        '--no-deploy' { $NoDeploy = $true }
    }
}

if ([string]::IsNullOrWhiteSpace($Label) -or [string]::IsNullOrWhiteSpace($Version)) {
    Write-Error "Usage: .\VISF-packager.ps1 --label <label> --version <version> (or -Label <label> -Version <version>)"
    exit 1
}

cargo test --lib --manifest-path mods/intimacy/Cargo.toml
cargo clippy --manifest-path payload/Cargo.toml


cargo build --release --manifest-path loader/Cargo.toml
cargo build --release --manifest-path payload/Cargo.toml

$path = 'D:\CodeStuff\GTAVI-dev-mods\VISF'
$dist  = "$path\dist\windows\VISF-$Version-$Label"
New-Item -ItemType Directory -Force "$dist\mods\intimacy" | Out-Null
Get-ChildItem -Path $path -Recurse -Filter '*.dll' -File |
    Where-Object { $_.Directory.Name -eq 'release' -and $_.FullName -notlike "$path\dist\*" } |
    ForEach-Object { Copy-Item $_.FullName $dist -Force }
# Copy a folder's contents (not the folder itself, which would nest it on a re-run).
function Copy-Folder([string]$From, [string]$To) {
    New-Item -ItemType Directory -Force $To | Out-Null
    Copy-Item "$From\*" $To -Recurse -Force
}
Copy-Folder "$path\packs" "$dist\mods\intimacy\packs"
# Climax clips + OCum assets (climax\ocum\*.bin): OCum does not start without them.
Copy-Folder "$path\mods\intimacy\climax" "$dist\mods\intimacy\climax"
Compress-Archive -Path "$dist\*" -DestinationPath "$dist.zip" -Force

if ($NoDeploy) { exit 0 }

# Deploy: both DLLs (old ones kept as .bak) and the climax folder to the game.
foreach ($dll in 'bbc_mods.dll', 'xinput1_4.dll') {
    $target = Join-Path $GameMods $dll
    try {
        if (Test-Path $target) { Copy-Item $target "$target.bak" -Force -ErrorAction Stop }
        Copy-Item (Join-Path $dist $dll) $target -Force -ErrorAction Stop
        Write-Host "deployed $target"
    } catch {
        Write-Error "could not copy $dll (is the game running?): $_"
        exit 1
    }
}
$gameClimax = Join-Path $GameMods 'mods\intimacy\climax'
Copy-Folder "$path\mods\intimacy\climax" $gameClimax
Write-Host "deployed $gameClimax"