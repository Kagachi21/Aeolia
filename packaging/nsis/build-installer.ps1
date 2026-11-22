<#
.SYNOPSIS
  Reproducible, side-by-side NSIS installer build for the validated native
  Aeolia build (issue #25, ADR-0006). No deploy to the active app.

.DESCRIPTION
  1. Verifies the current validated source revision and Golden Matrix report.
  2. Fails fast on stale/contradictory prior evidence (the release blocker).
  3. Builds the release binary with cargo using the validated flags.
  4. Stages the binary + VALIDATION.json, compiles AeoliaNative.nsi with the
     discovered NSIS, and writes a revision-stamped installer + build record.
  5. Verifies the installer is a PE, that recorded hashes/sizes match real
     bytes, and (best effort) lists the embedded VALIDATION.json with 7za.

  The validated native source target is PINNED in VALIDATED_SOURCE.json, not
  taken from packaging HEAD: a packaging-only commit must never make a correct
  installer look stale. Native/shader source drift after validation is a hard
  failure.

  Run via the PowerShell tool (or `powershell.exe -NoProfile -File ...`).
  This script never installs or runs the produced installer.
#>
[CmdletBinding()]
param(
    [string] $RepoRoot = '',
    [string] $ArtifactsDir = '',
    [string] $MakensisPath = '',
    [string] $SevenZipPath = '',
    [string] $TargetDir = '',
    [string] $ValidatedSourcePath = '',
    [string] $SourceRevision = '',
    [string] $SourceRevisionShort = '',
    [string] $CurrentNativeTreeHash = '',
    [switch] $Verify,
    [switch] $SkipBuild
)

$ErrorActionPreference = 'Stop'

# ---------- small helpers ----------
function Fail([string] $msg) {
    Write-Host ''
    Write-Host "FAILED: $msg" -ForegroundColor Red
    exit 1
}
function Get-Sha256([string] $path) {
    return (Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash.ToLowerInvariant()
}
function Get-UtcNow() {
    return (Get-Date).ToUniversalTime().ToString('yyyy-MM-ddTHH:mm:ssZ')
}
function Find-GitExe() {
    if ($env:GIT_EXE) { return $env:GIT_EXE }
    $cmd = Get-Command git.exe -ErrorAction SilentlyContinue
    if ($cmd) { return $cmd.Source }
    foreach ($p in @(
        'C:\Program Files\WorkBuddyAI\resources\vendor\PortableGit\mingw64\bin\git.exe',
        'C:\Program Files\WorkBuddyAI\resources\vendor\PortableGit\cmd\git.exe',
        'C:\Program Files\Git\cmd\git.exe',
        'C:\Program Files\Git\bin\git.exe')) {
        if (Test-Path $p) { return $p }
    }
    return $null
}
function Find-Makensis() {
    if ($env:MAKENSIS_PATH) { return $env:MAKENSIS_PATH }
    $cmd = Get-Command makensis.exe -ErrorAction SilentlyContinue
    if ($cmd) { return $cmd.Source }
    # Read-only discovery: NSIS bundled in electron-builder's local cache.
    $cache = Join-Path $env:LOCALAPPDATA 'electron-builder\cache'
    $found = Get-ChildItem -Path $cache -Recurse -Filter makensis.exe -ErrorAction SilentlyContinue |
             Where-Object { $_.FullName -like '*\Bin\makensis.exe' } | Select-Object -First 1
    if ($found) { return $found.FullName }
    return $null
}
function Find-SevenZip() {
    if ($env:SEVENZIP_PATH) { return $env:SEVENZIP_PATH }
    # Prefer the full 7z.exe: the standalone 7za.exe cannot decode NSIS.
    foreach ($p in @(
        'C:\Program Files\7-Zip\7z.exe',
        'C:\Program Files (x86)\7-Zip\7z.exe')) {
        if (Test-Path $p) { return $p }
    }
    $cmd = Get-Command 7z.exe -ErrorAction SilentlyContinue
    if ($cmd) { return $cmd.Source }
    $cmd = Get-Command 7za.exe -ErrorAction SilentlyContinue
    if ($cmd) { return $cmd.Source }
    $cache = Join-Path $env:LOCALAPPDATA 'electron-builder\cache'
    $found = Get-ChildItem -Path $cache -Recurse -Filter 7za.exe -ErrorAction SilentlyContinue | Select-Object -First 1
    if ($found) { return $found.FullName }
    return $null
}
function Write-Utf8NoBom([string] $path, [string] $content) {
    $enc = New-Object System.Text.UTF8Encoding($false)
    [System.IO.File]::WriteAllText($path, $content + "`n", $enc)
}
function Get-PriorRecord([string] $artifactsDir) {
    $latestPath = Join-Path $artifactsDir 'LATEST.json'
    if (-not (Test-Path -LiteralPath $latestPath)) {
        Write-Host '[gate] no LATEST.json found -> first build, no prior evidence to contradict.'
        return $null
    }
    $latest = Get-Content -LiteralPath $latestPath -Raw | ConvertFrom-Json
    $recordName = [string] $latest.build_record
    if (-not $recordName) { Fail "LATEST.json has no build_record pointer (stale or malformed evidence)." }
    $recordPath = Join-Path $artifactsDir $recordName
    if (-not (Test-Path -LiteralPath $recordPath)) {
        Fail "STALE ARTIFACT BLOCKER: LATEST.json points to missing build record '$recordName'."
    }
    return (Get-Content -LiteralPath $recordPath -Raw | ConvertFrom-Json)
}

# ---------- resolve paths / tools ----------
if (-not $RepoRoot) { $RepoRoot = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path }
$RepoRoot = (Resolve-Path -LiteralPath $RepoRoot).Path
if (-not $ArtifactsDir) { $ArtifactsDir = $PSScriptRoot }
if (-not (Test-Path -LiteralPath $ArtifactsDir)) { New-Item -ItemType Directory -Path $ArtifactsDir -Force | Out-Null }
$ArtifactsDir = (Resolve-Path -LiteralPath $ArtifactsDir).Path
if (-not $TargetDir) { $TargetDir = Join-Path $env:TEMP 'aeolia-ticket25-target' }

$cargoBin = Join-Path $env:USERPROFILE '.cargo\bin'
if (Test-Path $cargoBin) { $env:PATH = "$cargoBin;$env:PATH" }

$gitExe = Find-GitExe
if (-not $gitExe) { Fail 'git.exe not found; set GIT_EXE to its full path.' }

# ---------- validated source identity (pinned; NOT packaging HEAD) ----------
# Installer evidence is tied to the validated native source, not to whichever
# commit happens to add the packaging files. Using packaging HEAD here would be
# self-referential: committing the installer would bump HEAD and falsely mark
# the installer stale on the next -Verify.
if (-not $ValidatedSourcePath) { $ValidatedSourcePath = Join-Path $PSScriptRoot 'VALIDATED_SOURCE.json' }
if (-not (Test-Path -LiteralPath $ValidatedSourcePath)) {
    Fail "Pinned validated-source marker missing: $ValidatedSourcePath"
}
$validated = Get-Content -LiteralPath $ValidatedSourcePath -Raw | ConvertFrom-Json
$pinnedRev = ([string] $validated.source_revision).ToLowerInvariant()
$pinnedShort = ([string] $validated.source_revision_short).ToLowerInvariant()
$pinnedNativePath = [string] $validated.native_tree_path
$pinnedNativeHash = ([string] $validated.native_tree_hash).ToLowerInvariant()
$pinnedShaderPath = [string] $validated.shader_tree_path
$pinnedShaderHash = ([string] $validated.shader_tree_hash).ToLowerInvariant()
$pinnedReportHash = ([string] $validated.matrix_report_sha256).ToLowerInvariant()
$headRev = (& $gitExe -C $RepoRoot rev-parse HEAD).Trim()

if ($pinnedRev.Length -ne 40) { Fail "VALIDATED_SOURCE.json source_revision '$pinnedRev' is not a 40-char sha." }
if (-not $pinnedNativePath -or $pinnedNativeHash.Length -ne 40) {
    Fail 'VALIDATED_SOURCE.json has an invalid native_tree_hash.'
}
# Explicit params still override the pin (e.g. a CI job with a different target).
if ($SourceRevision) { $pinnedRev = $SourceRevision.ToLowerInvariant() }
if ($SourceRevisionShort) { $pinnedShort = $SourceRevisionShort.ToLowerInvariant() }
$Rev = $pinnedRev
$Short = $pinnedShort
if ($Short.Length -lt 7) { $Short = $Rev.Substring(0, 12) }

# Sanity: the pinned marker must describe a real commit with that native tree.
$revSpec = $Rev + ':' + $pinnedNativePath
$markerTree = (& $gitExe -C $RepoRoot rev-parse $revSpec).Trim().ToLowerInvariant()
if ($markerTree -ne $pinnedNativeHash) {
    Fail "VALIDATED_SOURCE.json is inconsistent: native_tree_hash $pinnedNativeHash does not equal git rev-parse '$revSpec' ($markerTree)."
}

# Source-drift gate: packaging commits are fine; native/shader source changes are not.
$headSpec = 'HEAD:' + $pinnedNativePath
$currentNativeHash = if ($CurrentNativeTreeHash) {
    $CurrentNativeTreeHash.ToLowerInvariant()
} else {
    (& $gitExe -C $RepoRoot rev-parse $headSpec).Trim().ToLowerInvariant()
}
if ($currentNativeHash -ne $pinnedNativeHash) {
    Fail "VALIDATED SOURCE DRIFT: current HEAD:$pinnedNativePath tree $currentNativeHash does not match pinned validated tree $pinnedNativeHash ($Rev). Re-validate and update VALIDATED_SOURCE.json explicitly."
}
if ($pinnedShaderPath -and $pinnedShaderHash.Length -eq 40) {
    $headShaderSpec = 'HEAD:' + $pinnedShaderPath
    $currentShaderHash = (& $gitExe -C $RepoRoot rev-parse $headShaderSpec).Trim().ToLowerInvariant()
    if ($currentShaderHash -ne $pinnedShaderHash) {
        Fail "VALIDATED SOURCE DRIFT: current HEAD:$pinnedShaderPath tree $currentShaderHash does not match pinned validated tree $pinnedShaderHash ($Rev). Re-validate and update VALIDATED_SOURCE.json explicitly."
    }
}

$reportRel = [string] $validated.matrix_report_path
if (-not $reportRel) { $reportRel = 'native/aeolia-shell/reports/golden-matrix-full-2026-11-22.md' }
$reportPath = Join-Path $RepoRoot ($reportRel -replace '/', '\')
if (-not (Test-Path -LiteralPath $reportPath)) { Fail "Golden Matrix report missing: $reportPath" }
$reportHash = Get-Sha256 $reportPath
if ($pinnedReportHash -and $reportHash -ne $pinnedReportHash) {
    Fail "VALIDATED SOURCE DRIFT: current matrix report sha256 $reportHash does not match pinned $pinnedReportHash ($Rev)."
}

Write-Host "[source] pinned validated revision=$Rev (packaging HEAD=$headRev)"
Write-Host "[source] native tree=$pinnedNativeHash (current $currentNativeHash) OK"
Write-Host "[source] report=$reportRel sha256=$reportHash"

# ---------- tools ----------
if (-not $MakensisPath) { $MakensisPath = Find-Makensis }
if (-not $MakensisPath -or -not (Test-Path -LiteralPath $MakensisPath)) {
    Fail 'makensis.exe not found. Set MAKENSIS_PATH to the full path (read-only discovery also checks electron-builder NSIS cache).'
}
$NsisVersion = (& $MakensisPath -VERSION).Trim()
if (-not $NsisVersion) { $NsisVersion = 'unknown' }
$SevenZipPath = Find-SevenZip
Write-Host "[nsis] version=$NsisVersion path=$MakensisPath"
if ($SevenZipPath) { Write-Host "[7za] path=$SevenZipPath" } else { Write-Host '[7za] not found (embedded-archive listing will be skipped)' }

# ---------- gate phase A: revision/report markers (runs before any mutation) ----------
# Check the LATEST pointer and EVERY revision-stamped build record in the
# artifacts dir: any stale record is a release blocker, not just the active one.
$prior = Get-PriorRecord $ArtifactsDir
$allRecordPaths = @(
    Get-ChildItem -LiteralPath $ArtifactsDir -Filter 'build-record-*.json' -File -ErrorAction SilentlyContinue |
    ForEach-Object { $_.FullName }
)
$problems = @()
if ($null -ne $prior) {
    $priorRev = ([string] $prior.source_revision).ToLowerInvariant()
    if ($priorRev -ne $Rev) { $problems += "LATEST record revision $priorRev does not match validated revision $Rev" }
    $priorReport = ([string] $prior.matrix_report_sha256).ToLowerInvariant()
    if ($priorReport -ne $reportHash) { $problems += "LATEST record matrix report sha256 $priorReport does not match $reportHash" }
}
foreach ($rp in $allRecordPaths) {
    $r = Get-Content -LiteralPath $rp -Raw | ConvertFrom-Json
    $rRev = ([string] $r.source_revision).ToLowerInvariant()
    if ($rRev -ne $Rev) { $problems += "build record '$(Split-Path $rp -Leaf)' has stale revision $rRev" }
    $rReport = ([string] $r.matrix_report_sha256).ToLowerInvariant()
    if ($rReport -ne $reportHash) { $problems += "build record '$(Split-Path $rp -Leaf)' has stale matrix report sha256 $rReport" }
}
if ($problems.Count -gt 0) {
    Fail ("STALE ARTIFACT BLOCKER: stale evidence in '$ArtifactsDir': " + ($problems -join '; ') + '. Archive/remove it explicitly before rebuilding; this script will not silently overwrite or ship stale evidence.')
}
Write-Host "[gate] phase A (revision + report markers, $($allRecordPaths.Count) record(s)): PASS"

# ---------- binary ----------
$exePath = Join-Path $TargetDir 'release\aeolia-shell.exe'
$RustcVersion = (& rustc --version).Trim()
$CargoVersion = (& cargo --version).Trim()
$RustFlagsUsed = '-C link-arg=/DEBUG:NONE'
$BuildTs = Get-UtcNow

if (-not $Verify) {
    if (-not $SkipBuild) {
        $env:RUSTFLAGS = $RustFlagsUsed
        $env:CARGO_TARGET_DIR = $TargetDir
        $manifest = Join-Path $RepoRoot 'native\aeolia-shell\Cargo.toml'
        Write-Host "[build] cargo build --release (manifest=$manifest, target=$TargetDir)"
        & cargo build --release --manifest-path $manifest
        if ($LASTEXITCODE -ne 0) { Fail "cargo build --release failed (exit $LASTEXITCODE)." }
    } else {
        Write-Host '[build] skipped (-SkipBuild); reusing existing release binary.'
    }
}
if (-not (Test-Path -LiteralPath $exePath)) { Fail "release binary not found: $exePath" }
$binHash = Get-Sha256 $exePath
$binSize = (Get-Item -LiteralPath $exePath).Length
Write-Host "[binary] sha256=$binHash size=$binSize"

# ---------- gate phase B: binary/installer markers ----------
$problems = @()
foreach ($rp in $allRecordPaths) {
    $r = Get-Content -LiteralPath $rp -Raw | ConvertFrom-Json
    $recName = Split-Path $rp -Leaf
    $rBin = ([string] $r.binary.sha256).ToLowerInvariant()
    if ($rBin -ne $binHash) { $problems += "build record '$recName' binary sha256 $rBin does not match freshly built $binHash" }
    $rInstName = [string] $r.installer.file
    $rInstPath = Join-Path $ArtifactsDir $rInstName
    if (Test-Path -LiteralPath $rInstPath) {
        $actualInst = Get-Sha256 $rInstPath
        $recordedInst = ([string] $r.installer.sha256).ToLowerInvariant()
        if ($actualInst -ne $recordedInst) { $problems += "installer '$rInstName' bytes sha256 $actualInst do not match recorded $recordedInst" }
    } else {
        $problems += "installer file '$rInstName' referenced by '$recName' is missing"
    }
}
if ($problems.Count -gt 0) {
    Fail ("STALE ARTIFACT BLOCKER: evidence contradicts the current build: " + ($problems -join '; ') + '. Archive/remove it explicitly before rebuilding.')
}
Write-Host "[gate] phase B (binary + installer markers, $($allRecordPaths.Count) record(s)): PASS"

if ($Verify) {
    $instName = [string] $prior.installer.file
    $instPath = Join-Path $ArtifactsDir $instName
    $bytes = [System.IO.File]::ReadAllBytes($instPath)
    $isPe = ($bytes.Length -gt 1 -and $bytes[0] -eq 0x4D -and $bytes[1] -eq 0x5A)
    Write-Host "[verify] installer=$instName size=$($bytes.Length) pe_mz=$isPe"
    if (-not $isPe) { Fail 'installer is not a PE executable (missing MZ header).' }
    if ($SevenZipPath) {
        Write-Host '[verify] embedded VALIDATION.json entry (archive listing, no install):'
        & $SevenZipPath l $instPath VALIDATION.json
    }
    Write-Host '[verify] PASS: revision, hashes, sizes and PE header are consistent.'
    exit 0
}

# ---------- stage payload ----------
$stage = Join-Path $ArtifactsDir (".stage-$Short")
if (-not $stage.StartsWith($ArtifactsDir, [System.StringComparison]::OrdinalIgnoreCase)) {
    Fail 'refusing to touch a staging path outside ArtifactsDir.'
}
if (Test-Path -LiteralPath $stage) { Remove-Item -LiteralPath $stage -Recurse -Force }
New-Item -ItemType Directory -Path $stage -Force | Out-Null
Copy-Item -LiteralPath $exePath -Destination (Join-Path $stage 'AeoliaNative.exe') -Force

$validation = [ordered]@{
    schema                 = 'aeolia.nsis.validation.v1'
    source_revision        = $Rev
    source_revision_short  = $Short
    binary_sha256          = $binHash
    binary_size_bytes      = $binSize
    matrix_report_sha256   = $reportHash
    matrix_report_path     = $reportRel
    build_timestamp_utc    = $BuildTs
    toolchain              = [ordered]@{
        rustc          = $RustcVersion
        cargo          = $CargoVersion
        rustflags      = $RustFlagsUsed
        cargo_target_dir = $TargetDir
        nsis_version   = $NsisVersion
        nsis_path      = $MakensisPath
    }
    install_scope          = 'side-by-side only: $LOCALAPPDATA\Programs\AeoliaNativeParallel'
    msix                   = $false
    store_identity         = $false
    modifies_existing_app  = $false
}
$validationPath = Join-Path $stage 'VALIDATION.json'
Write-Utf8NoBom $validationPath ($validation | ConvertTo-Json -Depth 10)
$validationHash = Get-Sha256 $validationPath

# ---------- compile installer ----------
$nsi = Join-Path $PSScriptRoot 'AeoliaNative.nsi'
if (-not (Test-Path -LiteralPath $nsi)) { Fail "NSIS script missing: $nsi" }
$installerName = "AeoliaNative-$Short.exe"
$outPath = Join-Path $ArtifactsDir $installerName
$makensisArgs = @(
    "/DREV_FULL=$Rev",
    "/DREV_SHORT=$Short",
    "/DSTAGE=$stage",
    "/DOUTFILE=$outPath",
    $nsi
)
Write-Host "[nsis] compiling $installerName"
& $MakensisPath @makensisArgs
if ($LASTEXITCODE -ne 0) { Fail "makensis failed (exit $LASTEXITCODE)." }
if (-not (Test-Path -LiteralPath $outPath)) { Fail 'makensis did not produce the installer.' }

$instHash = Get-Sha256 $outPath
$instSize = (Get-Item -LiteralPath $outPath).Length
$instTs = Get-UtcNow
$bytes = [System.IO.File]::ReadAllBytes($outPath)
$isPe = ($bytes.Length -gt 1 -and $bytes[0] -eq 0x4D -and $bytes[1] -eq 0x5A)
if (-not $isPe) { Fail 'installer is not a PE executable (missing MZ header).' }

# ---------- external build record + pointer ----------
$record = [ordered]@{
    schema                = 'aeolia.nsis.build-record.v1'
    build_timestamp_utc   = $BuildTs
    source_revision       = $Rev
    source_revision_short = $Short
    matrix_report_sha256  = $reportHash
    matrix_report_path    = $reportRel
    binary                = [ordered]@{
        file       = 'AeoliaNative.exe'
        sha256     = $binHash
        size_bytes = $binSize
    }
    installer             = [ordered]@{
        file           = $installerName
        sha256         = $instHash
        size_bytes     = $instSize
        timestamp_utc  = $instTs
        pe_mz          = $true
    }
    embedded_validation_json = [ordered]@{
        file   = 'VALIDATION.json'
        sha256 = $validationHash
    }
    nsis                  = [ordered]@{ version = $NsisVersion; path = $MakensisPath }
    toolchain             = $validation.toolchain
    stale_artifact_gate   = 'pass'
    deployed_to_active_app = $false
}
$recordName = "build-record-$Short.json"
Write-Utf8NoBom (Join-Path $ArtifactsDir $recordName) ($record | ConvertTo-Json -Depth 10)

$latest = [ordered]@{
    schema            = 'aeolia.nsis.latest.v1'
    source_revision   = $Rev
    build_record      = $recordName
    installer         = $installerName
    binary_sha256     = $binHash
    installer_sha256  = $instHash
    updated_utc       = $instTs
}
Write-Utf8NoBom (Join-Path $ArtifactsDir 'LATEST.json') ($latest | ConvertTo-Json -Depth 10)

# ---------- final integrity + archive listing ----------
if ((Get-Sha256 $outPath) -ne $instHash) { Fail 'installer hash changed after recording.' }
if ((Get-Item -LiteralPath $outPath).Length -ne $instSize) { Fail 'installer size changed after recording.' }
if ($SevenZipPath) {
    Write-Host '[7za] embedded VALIDATION.json entry (archive listing, no install):'
    & $SevenZipPath l $outPath VALIDATION.json
}

Write-Host ''
Write-Host '=== BUILD SUMMARY ===' -ForegroundColor Green
Write-Host "source_revision=$Rev"
Write-Host "binary=$exePath"
Write-Host "binary_sha256=$binHash size=$binSize"
Write-Host "installer=$(Join-Path $ArtifactsDir $installerName)"
Write-Host "installer_sha256=$instHash size=$instSize utc=$instTs pe_mz=$isPe"
Write-Host "matrix_report_sha256=$reportHash"
Write-Host "nsis=$NsisVersion ($MakensisPath)"
Write-Host "build_record=$(Join-Path $ArtifactsDir $recordName)"
Write-Host 'stale_artifact_gate=pass | no deploy to active app | no MSIX/Store identity'
Write-Host 'NOTE: installer was NOT run. Install/update manually per README.md.'
exit 0
