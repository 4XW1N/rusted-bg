# Builds the release program: a single rusted-bg.exe in the output folder.
# Paths of this computer are replaced, so they do not end up inside it.
param([string]$Out = "$env:LOCALAPPDATA\rusted-bg-dist")
$ErrorActionPreference = 'Stop'
$root = $PSScriptRoot
$user = $env:USERPROFILE
$env:CARGO_TARGET_DIR = "$Out\target"
$flags = @("--remap-path-prefix=$user=user", "--remap-path-prefix=$($user.Replace('\', '/'))=user", "--remap-path-prefix=$root=rusted-bg")
$env:CARGO_ENCODED_RUSTFLAGS = $flags -join [char]0x1f
Push-Location $root
try {
    # Cargo reports progress on stderr, which must not count as an error here.
    $ErrorActionPreference = 'Continue'
    cargo build --release --locked -j4 -p manager
    if ($LASTEXITCODE) { throw 'The build failed.' }
    $ErrorActionPreference = 'Stop'
} finally { Pop-Location }
Copy-Item "$Out\target\release\rusted-bg.exe" "$Out\rusted-bg.exe" -Force
Get-FileHash "$Out\rusted-bg.exe" -Algorithm SHA256 | Format-List
