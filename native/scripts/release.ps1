# Builds a release of CyexsDock into native\release: the setup, a portable
# zip, SHA256SUMS.txt and latest.json, signed for the updater.
#
#   scripts\release.ps1 -Version 2.0.0 -NotesFile notes.md            only builds
#   scripts\release.ps1 -Version 2.0.0 -NotesFile notes.md -Publish   and publishes on GitHub
param(
    [Parameter(Mandatory = $true)][string]$Version,
    [string]$NotesFile,
    [switch]$Publish,
    # For trying updates: another address than GitHub's for the setup.
    [string]$SetupUrl,
    [switch]$SkipTests
)
$ErrorActionPreference = 'Stop'
$repo = 'Cyexs/CyexsDock'
$tag = "v$Version"
$native = (Resolve-Path "$PSScriptRoot\..").Path
$root = (Resolve-Path "$native\..").Path

function Invoke-Step([string]$label, [scriptblock]$body) {
    Write-Host "`n==> $label" -ForegroundColor Cyan
    $ErrorActionPreference = 'Continue'
    & $body
    $code = $LASTEXITCODE
    $ErrorActionPreference = 'Stop'
    if ($code -ne 0) { throw "$label failed (exit code $code)" }
}

if ($Version -notmatch '^\d+\.\d+\.\d+$') { throw 'Version must look like 2.0.0' }
$there = [regex]::Match((Get-Content "$native\Cargo.toml" -Raw), '(?m)^version = "([^"]*)"').Groups[1].Value
if ($there -ne $Version) { throw "Cargo.toml says $there, not $Version" }

# The key and its password live outside the repository and are never printed.
$keys = Join-Path $env:USERPROFILE '.tauri'
if (-not $env:TAURI_SIGNING_PRIVATE_KEY -and (Test-Path "$keys\cyexsdock.key")) { $env:TAURI_SIGNING_PRIVATE_KEY = (Get-Content "$keys\cyexsdock.key" -Raw).Trim() }
if (-not $env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD -and (Test-Path "$keys\cyexsdock.password")) { $env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD = (Get-Content "$keys\cyexsdock.password" -Raw).Trim() }
if (-not $env:TAURI_SIGNING_PRIVATE_KEY -or -not $env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD) { throw 'The signing key or its password is missing.' }

$makensis = @((Get-Command makensis -ErrorAction SilentlyContinue).Source, "${env:ProgramFiles(x86)}\NSIS\makensis.exe", "$env:LOCALAPPDATA\tauri\NSIS\makensis.exe") | Where-Object { $_ -and (Test-Path $_) } | Select-Object -First 1
if (-not $makensis) { throw 'NSIS not found.' }

if ($Publish) {
    if (git -C $root status --porcelain) { throw 'Commit everything first, so the tag is what was built.' }
    $ErrorActionPreference = 'Continue'; gh auth status *> $null; $in = $LASTEXITCODE -eq 0; $ErrorActionPreference = 'Stop'
    if (-not $in) { throw 'Not signed in to GitHub (gh auth login).' }
}
$notes = if ($NotesFile) { [IO.File]::ReadAllText((Resolve-Path $NotesFile).Path) } else { "CyexsDock $Version" }

$out = "$native\release"
if (Test-Path $out) { Remove-Item $out -Recurse -Force }
New-Item -ItemType Directory $out | Out-Null

Push-Location $native
try {
    if (-not $SkipTests) { Invoke-Step 'Testing' { cargo test --quiet } }
    Invoke-Step 'Building' { cargo build --release }
    $exe = "$native\target\release\cyexs.exe"
    $setup = "$out\CyexsDock-Setup-$Version.exe"
    Invoke-Step 'Packing the setup' { & $makensis /V2 /INPUTCHARSET UTF8 "/DVERSION=$Version" "/DEXE=$exe" "/DOUT=$setup" "$native\installer\setup.nsi" }
} finally { Pop-Location }

Push-Location $root
try {
    if (-not (Test-Path node_modules)) { Invoke-Step 'Fetching the signing tool' { bun install --frozen-lockfile } }
    Write-Host "`n==> Signing" -ForegroundColor Cyan
    $ErrorActionPreference = 'Continue'
    bun run tauri signer sign $setup *> $null
    $ErrorActionPreference = 'Stop'
    if (-not (Test-Path "$setup.sig")) { throw 'Signing failed.' }
} finally { Pop-Location }

$portable = "$out\CyexsDock-$Version-portable-windows-x64.zip"
$pack = "$out\portable"
New-Item -ItemType Directory $pack | Out-Null
Copy-Item $exe $pack
Copy-Item "$root\LICENSE" "$pack\LICENSE.txt"
Copy-Item "$native\LICENSE-PixelPerch" "$pack\LICENSE-PixelPerch.txt"
Compress-Archive -Path "$pack\*" -DestinationPath $portable
Remove-Item $pack -Recurse -Force

$utf8 = New-Object Text.UTF8Encoding $false
if (-not $SetupUrl) { $SetupUrl = "https://github.com/$repo/releases/download/$tag/CyexsDock-Setup-$Version.exe" }
$platform = [ordered]@{ signature = (Get-Content "$setup.sig" -Raw).Trim(); url = $SetupUrl }
$manifest = [ordered]@{
    version   = $Version
    notes     = $notes
    pub_date  = (Get-Date).ToUniversalTime().ToString('yyyy-MM-ddTHH:mm:ssZ')
    # Both names: 1.x asks for the second one first.
    platforms = [ordered]@{ 'windows-x86_64' = $platform; 'windows-x86_64-nsis' = $platform }
}
[IO.File]::WriteAllText("$out\latest.json", ($manifest | ConvertTo-Json -Depth 5), $utf8)
[IO.File]::WriteAllText("$out\notes.md", $notes, $utf8)
Remove-Item "$setup.sig"
$sums = @($setup, $portable) | ForEach-Object { '{0}  {1}' -f (Get-FileHash $_ -Algorithm SHA256).Hash.ToLower(), (Split-Path $_ -Leaf) }
[IO.File]::WriteAllText("$out\SHA256SUMS.txt", ($sums -join "`n") + "`n", $utf8)

$assets = @("$out\latest.json", $setup, $portable, "$out\SHA256SUMS.txt")
$assets | ForEach-Object { '{0}  {1:N2} MB' -f (Split-Path $_ -Leaf), ((Get-Item $_).Length / 1MB) }
if (-not $Publish) { Write-Host "`nNothing was pushed or published. The files are in $out" -ForegroundColor Yellow; return }

Invoke-Step 'Pushing' { git -C $root push origin HEAD }
$sha = (git -C $root rev-parse HEAD).Trim()
Invoke-Step 'Draft' { gh release create $tag --repo $repo --target $sha --title "CyexsDock $tag" --notes-file "$out\notes.md" --draft @assets }
Invoke-Step 'Publishing' { gh release edit $tag --repo $repo --draft=false --latest }
Write-Host "`nhttps://github.com/$repo/releases/tag/$tag" -ForegroundColor Green
