param([switch]$SkipBuild)
$ErrorActionPreference = 'Stop'
$projectRoot = Split-Path $PSScriptRoot -Parent
Push-Location $projectRoot
try {
    # Every build gets its own folder and zip; bump BUILD in src/app.rs instead of overwriting one.
    $buildMatch = [regex]::Match((Get-Content src/app.rs -Raw), 'pub const BUILD: &str = "([^"]+)"')
    if (-not $buildMatch.Success) { throw 'Cannot read build identifier' }
    $packageName = "GemCraft-$($buildMatch.Groups[1].Value)-win64"
    $msiName = "GemCraft-$($buildMatch.Groups[1].Value)-x64.msi"
    foreach ($existing in @("dist/$packageName", "dist/$packageName.zip", "dist/$msiName")) {
        if (Test-Path -LiteralPath $existing) { throw "$existing already exists; bump BUILD in src/app.rs for a new build" }
    }
    if (-not $SkipBuild) {
        cargo fmt --all -- --check
        if ($LASTEXITCODE -ne 0) { throw 'Formatting failed' }
        cargo test --locked --offline
        if ($LASTEXITCODE -ne 0) { throw 'Tests failed' }
        cargo clippy --locked --offline --all-targets -- -D warnings
        if ($LASTEXITCODE -ne 0) { throw 'Clippy failed' }
        cargo build --release --locked --offline
        if ($LASTEXITCODE -ne 0) { throw 'Release build failed' }
    }
    $packageDir = Join-Path $projectRoot "dist/$packageName"
    New-Item -ItemType Directory -Force -Path $packageDir | Out-Null
    Copy-Item -LiteralPath target/release/gemcraft.exe -Destination (Join-Path $packageDir 'GemCraft.exe')
    Copy-Item -LiteralPath target/release/gemcraft-mcp.exe -Destination (Join-Path $packageDir 'GemCraftMcp.exe')
    Copy-Item -LiteralPath README.md -Destination $packageDir
    Copy-Item -LiteralPath LICENSE.md -Destination $packageDir
    # The portable-data folder marks the zip as portable: settings stay beside the program.
    $portableDir = Join-Path $packageDir 'portable-data'
    New-Item -ItemType Directory -Force -Path $portableDir | Out-Null
    $portableNote = "GemCraft keeps its settings in this folder while it exists, so the whole GemCraft folder can be moved or copied to a USB stick.`r`nDelete this folder to keep settings in your user profile instead (the same place the installer uses).`r`n"
    [System.IO.File]::WriteAllText((Join-Path $portableDir 'README.txt'), $portableNote)
    $examplesDir = Join-Path $packageDir 'Examples'
    New-Item -ItemType Directory -Force -Path $examplesDir | Out-Null
    Copy-Item -LiteralPath 'assets/examples/Meetpoint Demo.gemcraft' -Destination $examplesDir
    Copy-Item -LiteralPath 'assets/examples/Manual Square.gemcraft' -Destination $examplesDir
    Copy-Item -LiteralPath 'assets/examples/Girdle Phase Mismatch.gemcraft' -Destination $examplesDir
    Copy-Item -LiteralPath 'assets/examples/Optimizer Demo.gemcraft' -Destination $examplesDir
    Copy-Item -LiteralPath 'assets/examples/Round Brilliant Highlite.gemcraft' -Destination $examplesDir
    Copy-Item -LiteralPath 'tests/fixtures/interchange/off_tooth.asc' -Destination (Join-Path $examplesDir 'Off-tooth Gear Review.asc')
    Copy-Item -LiteralPath 'assets/examples/Studio light map.png' -Destination $examplesDir
    Copy-Item -LiteralPath 'assets/examples/Example lighting.json' -Destination $examplesDir
    $dataVueDir = Join-Path $examplesDir 'DataVue Synthetic'
    New-Item -ItemType Directory -Force -Path $dataVueDir | Out-Null
    foreach ($name in @('DLIST.DBF','GASC0101.STO','README.md')) { Copy-Item -LiteralPath (Join-Path 'tests/fixtures/datavue' $name) -Destination $dataVueDir }
    $docsDir = Join-Path $packageDir 'docs'
    New-Item -ItemType Directory -Force -Path $docsDir | Out-Null
    $guideNames = @('MATERIAL_PRESETS.md', 'M3_OPTICAL_PREVIEW.md', 'M4_EXPORTS.md', 'M4_PDF_PRINTING.md', 'M3_CUTTING_ASSISTANT.md', 'M3_SIZE_YIELD.md', 'M3_MANUAL_OPTIMIZER.md', 'M3_TILT_PERFORMANCE.md', 'M3_LIGHT_PATH_VIEWER.md', 'M4_OUTPUTS.md', 'M4_DATAVUE.md', 'M4_ASSETS.md', 'M4_HIDDEN_TOOLS.md', 'OFFLINE_HELP.md')
    $guideNames += 'AUTO_OPTIMIZER.md'
    $guideNames += 'DISPERSION_RENDERING.md'
    $guideNames += 'SHARED_MATERIAL.md'
    $guideNames += 'UI_TERMS.md'
    $guideNames += 'M5_PROPORTION_EDITING.md'
    $guideNames += 'DESIGN_LIBRARY_AND_MCP.md'
    $guideNames += 'RELEASE_SECURITY.md'
    $guideNames += 'BENCH_COMPANION.md'
    $guideNames += 'INSTALLING.md'
    foreach ($guide in $guideNames) { Copy-Item -LiteralPath (Join-Path 'docs' $guide) -Destination $docsDir }
    $metadataText = cargo metadata --locked --offline --filter-platform x86_64-pc-windows-msvc --format-version 1
    if ($LASTEXITCODE -ne 0) { throw 'Dependency inventory failed' }
    $metadata = $metadataText | ConvertFrom-Json
    $notices = [System.Text.StringBuilder]::new()
    [void]$notices.AppendLine('GemCraft third-party dependency notices')
    [void]$notices.AppendLine('Includes the locked dependency graph for the Windows x64 MSVC target.')
    foreach ($package in ($metadata.packages | Where-Object source | Sort-Object name,version)) {
        [void]$notices.AppendLine("`n===== $($package.name) $($package.version) =====")
        [void]$notices.AppendLine("SPDX declaration: $($package.license)")
        [void]$notices.AppendLine("Repository: $($package.repository)")
        $crateDir = Split-Path $package.manifest_path -Parent
        $noticeFiles = @(Get-ChildItem -LiteralPath $crateDir -File | Where-Object { $_.Name -match '^(LICENSE|LICENCE|COPYING|NOTICE)' })
        if ($package.license_file) { $noticeFiles += Get-Item -LiteralPath (Join-Path $crateDir $package.license_file) }
        if ($package.name -eq 'epaint_default_fonts') {
            $noticeFiles += Get-ChildItem -LiteralPath (Join-Path $crateDir 'fonts') -Filter '*.txt' -File
        }
        foreach ($file in ($noticeFiles | Sort-Object FullName -Unique)) {
            [void]$notices.AppendLine("--- $($file.Name) ---")
            [void]$notices.AppendLine((Get-Content -LiteralPath $file.FullName -Raw))
        }
    }
    $noticePath = Join-Path $packageDir 'THIRD_PARTY_NOTICES.txt'
    [System.IO.File]::WriteAllText($noticePath, $notices.ToString())
    $archivePath = Join-Path $projectRoot "dist/$packageName.zip"
    # Explicit allowlist: never package a test session's portable-data or unrelated files.
    $packageFiles = @('GemCraft.exe', 'GemCraftMcp.exe', 'README.md', 'LICENSE.md', 'THIRD_PARTY_NOTICES.txt') | ForEach-Object { Join-Path $packageDir $_ }
    $packageFiles += Join-Path $examplesDir 'Meetpoint Demo.gemcraft'
    $packageFiles += Join-Path $examplesDir 'Manual Square.gemcraft'
    $packageFiles += Join-Path $examplesDir 'Girdle Phase Mismatch.gemcraft'
    $packageFiles += Join-Path $examplesDir 'Optimizer Demo.gemcraft'
    $packageFiles += Join-Path $examplesDir 'Round Brilliant Highlite.gemcraft'
    $packageFiles += Join-Path $examplesDir 'Off-tooth Gear Review.asc'
    $packageFiles += Join-Path $examplesDir 'Studio light map.png'
    $packageFiles += Join-Path $examplesDir 'Example lighting.json'
    $packageFiles += @('DLIST.DBF','GASC0101.STO','README.md') | ForEach-Object { Join-Path $dataVueDir $_ }
    $packageFiles += $guideNames | ForEach-Object { Join-Path $docsDir $_ }
    # Preserve the Examples directory; each member is allowlisted above.
    $archiveFiles = @($packageFiles | Where-Object { (Split-Path $_ -Parent) -notin @($examplesDir, $docsDir, $dataVueDir) }) + @($examplesDir, $docsDir, $portableDir)
    if (@(Get-ChildItem -LiteralPath $portableDir -Force).Count -ne 1) { throw 'Unexpected entries in packaged portable-data folder' }
    $actualExamples = @(Get-ChildItem -LiteralPath $examplesDir -Recurse -File -Force | ForEach-Object FullName | Sort-Object)
    $expectedExamples = @($packageFiles | Where-Object { $_.StartsWith($examplesDir + [IO.Path]::DirectorySeparatorChar) } | Sort-Object)
    if (Compare-Object $expectedExamples $actualExamples) { throw 'Unexpected entries in packaged Examples folder' }
    if (@(Get-ChildItem -LiteralPath $docsDir -Force).Count -ne $guideNames.Count) { throw 'Unexpected entries in packaged docs folder' }
    Compress-Archive -LiteralPath $archiveFiles -DestinationPath $archivePath -CompressionLevel Optimal -Force
    Get-FileHash -LiteralPath $archivePath -Algorithm SHA256
    Get-Item -LiteralPath $archivePath | Select-Object FullName,Length
    # Windows installer. WiX 5 is installed in .tools/wix on first use.
    $wix = Join-Path $projectRoot '.tools/wix/wix.exe'
    if (-not (Test-Path -LiteralPath $wix)) {
        dotnet tool install --tool-path (Join-Path $projectRoot '.tools/wix') wix --version 5.0.2
        if ($LASTEXITCODE -ne 0) { throw 'WiX install failed' }
    }
    & $wix extension add -g WixToolset.UI.wixext/5.0.2 | Out-Null
    $msiVersion = [regex]::Match($buildMatch.Groups[1].Value, '^\d+\.\d+\.\d+').Value
    if (-not $msiVersion) { throw 'BUILD must start with a numeric version for the installer' }
    $msiPath = Join-Path $projectRoot "dist/$msiName"
    & $wix build installer/windows/GemCraft.wxs -arch x64 -ext WixToolset.UI.wixext -d "Version=$msiVersion" -d "Source=$packageDir" -o $msiPath
    if ($LASTEXITCODE -ne 0) { throw 'Installer build failed' }
    Remove-Item -LiteralPath ([IO.Path]::ChangeExtension($msiPath, '.wixpdb')) -ErrorAction SilentlyContinue
    Get-FileHash -LiteralPath $msiPath -Algorithm SHA256
    Get-Item -LiteralPath $msiPath | Select-Object FullName,Length
} finally { Pop-Location }
