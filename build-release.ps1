# Builds the programs for a release: rusted-bg-windows-x64.zip in the output folder.
# Paths of this computer are replaced, so they do not end up inside the programs.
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
    cargo build --release --locked -j4 -p manager -p renderer
    if ($LASTEXITCODE) { throw 'The build failed.' }
    $ErrorActionPreference = 'Stop'
} finally { Pop-Location }
$folder = "$Out\Rusted BG"
New-Item -ItemType Directory -Force $folder | Out-Null
Copy-Item "$Out\target\release\rusted-bg.exe", "$Out\target\release\rusted-bg-renderer.exe", "$root\THIRD-PARTY-LICENSES.txt" $folder -Force
# Compress-Archive in Windows PowerShell writes backslashes, which some unzip tools reject.
$zip = "$Out\rusted-bg-windows-x64.zip"
if (Test-Path $zip) { Remove-Item $zip }
& "$env:SystemRoot\System32\tar.exe" -a -c -f $zip -C $Out 'Rusted BG'
if ($LASTEXITCODE) { throw 'The zip could not be written.' }
Get-FileHash "$Out\rusted-bg-windows-x64.zip" -Algorithm SHA256 | Format-List
