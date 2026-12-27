# VISF packager for PengVIn (native Linux). VISF ships as the BBC Mods core, libbbc_mods.so,
# so the separate BBC mods (VI-Body, Lucia Emotes, Car Wardrobe, Salon Plus) find it.
# Builds inside WSL, then assembles dist\linux\VISF-<Version>-<Label>\bbc-mods\ and its .zip.
#
# Usage (from anywhere, Windows PowerShell 5.1 or 7):
#   .\VISF-packager-linux.ps1 --label <label> --version <version> [--skip-tests]
#   (or -Label x -Version y -SkipTests; nothing binds by position)
#
# Install on the Linux machine: unzip into PengVIn's title.mods folder, so it holds bbc-mods\mod.toml.
# Then delete an old title.mods/visf/ folder (two copies of VISF would both hook the game).
[CmdletBinding(PositionalBinding = $false)]
param(
    [string]$Label,
    [string]$Version,
    [string]$Distro = 'Ubuntu',
    [switch]$SkipTests,
    [Parameter(ValueFromRemainingArguments = $true)]
    [string[]]$ExtraArgs
)

for ($i = 0; $i -lt $ExtraArgs.Count; $i++) {
    switch ($ExtraArgs[$i]) {
        '--label' { if ($i + 1 -lt $ExtraArgs.Count) { $Label = $ExtraArgs[++$i] } }
        '--version' { if ($i + 1 -lt $ExtraArgs.Count) { $Version = $ExtraArgs[++$i] } }
        '--distro' { if ($i + 1 -lt $ExtraArgs.Count) { $Distro = $ExtraArgs[++$i] } }
        '--skip-tests' { $SkipTests = $true }
        default { Write-Error "unknown argument: $($ExtraArgs[$i])"; exit 1 }
    }
}

if ([string]::IsNullOrWhiteSpace($Label) -or [string]::IsNullOrWhiteSpace($Version)) {
    Write-Error "Usage: .\VISF-packager-linux.ps1 --label <label> --version <version> [--skip-tests]"
    exit 1
}

$ErrorActionPreference = 'Stop'
$root = $PSScriptRoot
$minGlibc = [version]'2.39'   # PengVIn's minimum

function Fail($msg) { Write-Host "FAILED: $msg" -ForegroundColor Red; exit 1 }
function Step($msg) { Write-Host "`n== $msg" -ForegroundColor Cyan }

# Runs a bash command in the WSL distro with Rust on PATH; returns its output lines.
function Invoke-Wsl([string]$cmd) {
    $out = & wsl.exe -d $Distro -- bash -lc "source ~/.cargo/env 2>/dev/null; $cmd" 2>&1
    $script:wslExit = $LASTEXITCODE
    return $out
}

# ---------------------------------------------------------------- checks
Step 'Checks'
if (-not (Get-Command wsl.exe -ErrorAction SilentlyContinue)) {
    Fail 'WSL is not installed. Run: wsl --install -d Ubuntu'
}
$distros = (& wsl.exe -l -q) -replace "`0", '' | ForEach-Object { $_.Trim() } | Where-Object { $_ }
if ($distros -notcontains $Distro) { Fail "WSL distro '$Distro' not found (have: $($distros -join ', '))." }
if (-not (Test-Path "$root\pengvin\Cargo.toml")) {
    Fail "pengvin\Cargo.toml missing. Check out the branch with the PengVIn port (feature/pengvin-port)."
}

$cargoV = Invoke-Wsl 'cargo --version'
if ($wslExit -ne 0) { Fail "Rust is not installed in WSL. In $Distro run: curl https://sh.rustup.rs -sSf | sh" }
$ccV = Invoke-Wsl 'cc --version | head -1'
if ($wslExit -ne 0) { Fail "No C compiler in WSL. In $Distro run: sudo apt install build-essential" }
Write-Host "  WSL $Distro | $cargoV | $ccV"

$wslRoot = (Invoke-Wsl "wslpath -a '$($root -replace '\\','/')'") | Select-Object -Last 1
if ($wslExit -ne 0 -or -not $wslRoot) { Fail "wslpath could not map $root" }

# ---------------------------------------------------------------- tests (shared gameplay code, Windows side)
if (-not $SkipTests) {
    Step 'Tests (mods/intimacy, mods/vi-body, mods/ragdoll, Windows host)'
    foreach ($crate in 'intimacy', 'vi-body', 'ragdoll') {
        cargo test --lib --manifest-path "$root\mods\$crate\Cargo.toml"
        if ($LASTEXITCODE -ne 0) { Fail "cargo test failed (mods/$crate)." }
    }
}

# ---------------------------------------------------------------- Linux build
# Target dir lives on the Linux filesystem: much faster than /mnt/d, and never mixes with Windows builds.
Step 'Clippy + release build in WSL (pengvin/Cargo.toml)'
$build = "cd '$wslRoot' && export CARGO_TARGET_DIR=`$HOME/visf-target && " +
         "cargo clippy --release --manifest-path pengvin/Cargo.toml && " +
         "cargo build --release --manifest-path pengvin/Cargo.toml"
& wsl.exe -d $Distro -- bash -lc "source ~/.cargo/env 2>/dev/null; $build"
if ($LASTEXITCODE -ne 0) { Fail 'Linux build failed (output above).' }

$so = '$HOME/visf-target/release/libbbc_mods.so'
$glibc = Invoke-Wsl "objdump -T $so | grep -o 'GLIBC_[0-9.]*' | sort -uV | tail -1"
if ($wslExit -eq 0 -and $glibc -match 'GLIBC_([0-9.]+)') {
    $need = [version]$Matches[1]
    if ($need -gt $minGlibc) {
        Write-Host "  WARNING: libbbc_mods.so needs glibc $need; PengVIn only requires $minGlibc. Older Linux installs may refuse to load it." -ForegroundColor Yellow
    } else { Write-Host "  needs glibc $need (PengVIn minimum $minGlibc): OK" }
}

# Last word of each `nm` line is the symbol (no awk: wsl.exe runs this through a shell, which eats `$3`).
$exports = Invoke-Wsl "nm -D --defined-only $so" | ForEach-Object { ("$_".Trim() -split '\s+')[-1] }
$missing = @('pengvin_mod_entry', 'bbc_sdk_version', 'bbc_sdk_register_switch', 'bbc_sdk_register_choice',
             'bbc_sdk_set_dynamic_label', 'bbc_sdk_log', 'bbc_sdk_detour', 'visf_sound_event') |
    Where-Object { $exports -notcontains $_ }
if ($missing) { Fail "libbbc_mods.so is missing exports the other BBC mods need: $($missing -join ', ')" }
Write-Host "  exports pengvin_mod_entry + bbc_sdk_* (VI-Body, Lucia Emotes, Car Wardrobe, Salon Plus can find it): OK"

# ---------------------------------------------------------------- assemble
Step 'Assemble'
$dist = "$root\dist\linux\VISF-$Version-$Label"
$mod  = "$dist\bbc-mods"
if (Test-Path $dist) { Remove-Item $dist -Recurse -Force }
if (Test-Path "$dist.zip") { Remove-Item "$dist.zip" -Force }
New-Item -ItemType Directory -Force $mod | Out-Null

$wslMod = (Invoke-Wsl "wslpath -a '$($mod -replace '\\','/')'") | Select-Object -Last 1
Invoke-Wsl "cp $so '$wslMod/'" | Out-Null
if ($wslExit -ne 0) { Fail 'Could not copy libbbc_mods.so out of WSL.' }
Copy-Item "$root\pengvin\mod.toml" $mod
Copy-Item "$root\packs" "$mod\packs" -Recurse
# Climax clips + OCum assets, next to packs\ (pack.rs looks for climax\ as a sibling of packs\).
Copy-Item "$root\mods\intimacy\climax" "$mod\climax" -Recurse

$bytes = [System.IO.File]::ReadAllBytes("$mod\libbbc_mods.so")
if ($bytes.Length -lt 4 -or $bytes[0] -ne 0x7F -or $bytes[1] -ne 0x45 -or $bytes[2] -ne 0x4C -or $bytes[3] -ne 0x46) {
    Fail 'libbbc_mods.so is not an ELF file.'
}

# Zip with forward-slash entry names (Windows PowerShell's Compress-Archive writes backslashes,
# which Linux unzip turns into odd file names).
Add-Type -AssemblyName System.IO.Compression, System.IO.Compression.FileSystem
$zip = [System.IO.Compression.ZipFile]::Open("$dist.zip", 'Create')
try {
    Get-ChildItem $dist -Recurse -File | ForEach-Object {
        $entry = $_.FullName.Substring($dist.Length + 1) -replace '\\', '/'
        [System.IO.Compression.ZipFileExtensions]::CreateEntryFromFile($zip, $_.FullName, $entry, 'Optimal') | Out-Null
    }
} finally { $zip.Dispose() }

$soKb = [math]::Round($bytes.Length / 1KB)
$packs = (Get-ChildItem "$mod\packs" -Directory).Count
Write-Host "`nDone:" -ForegroundColor Green
Write-Host "  $dist\bbc-mods\  (libbbc_mods.so $soKb KB, mod.toml, $packs pack folders, climax)"
Write-Host "  $dist.zip"
Write-Host "Install: unzip into PengVIn's title.mods folder (it replaces any bbc-mods\ core there), enable 'BBC Mods (VISF)' in PengVIn's launcher."
Write-Host "Delete the old title.mods/visf/ folder if you have one: two copies of VISF would both hook the game." -ForegroundColor Yellow
