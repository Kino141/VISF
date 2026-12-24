param(
    [string]$Label,
    [string]$Version,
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
Copy-Item packs "$dist\mods\intimacy\packs" -Recurse -Force
Copy-Item mods\intimacy\climax "$dist\mods\intimacy\climax" -Recurse -Force
Compress-Archive -Path "$dist\*" -DestinationPath "$dist.zip" -Force