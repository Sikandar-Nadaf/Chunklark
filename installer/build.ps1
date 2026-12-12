param([string]$Compiler, [string]$FFmpegDir)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
$oldFlags = $env:RUSTFLAGS
Push-Location $root
try {
    if (!$Compiler) {
        $Compiler = @(
            "$root\target\inno\ISCC.exe"
            (Get-Command ISCC.exe -ErrorAction SilentlyContinue).Source
            "$env:LOCALAPPDATA\Programs\Inno Setup 7\ISCC.exe"
            "$env:ProgramFiles\Inno Setup 7\ISCC.exe"
            "$env:ProgramFiles\Inno Setup 7 (64-bit)\ISCC.exe"
        ) | Where-Object { $_ -and (Test-Path -LiteralPath $_) } | Select-Object -First 1
    }
    if (!$Compiler) { throw 'Pass -Compiler with the path to ISCC.exe.' }
    if (!$FFmpegDir) {
        $FFmpegDir = (Get-Item (Get-Command ffmpeg.exe).Source).Directory.Parent.FullName
    }
    $stage = "$root\target\installer"
    $ext = "$stage\extension"
    New-Item -ItemType Directory -Force -Path $ext | Out-Null
    $version = (Get-Content Cargo.toml | Select-String '^version = "([\d.]+)"$').Matches[0].Groups[1].Value
    if (!$version) { throw 'Missing Cargo version' }
    # Link the MSVC runtime into both binaries, including the native host.
    $env:RUSTFLAGS = "$oldFlags -C target-feature=+crt-static".Trim()
    cargo build --release --locked --features desktop --target x86_64-pc-windows-msvc --target-dir target
    if ($LASTEXITCODE) { throw 'Release build failed' }

    Copy-Item -LiteralPath "$FFmpegDir\bin\ffmpeg.exe" -Destination "$stage\ffmpeg.exe" -Force
    Copy-Item -LiteralPath "$FFmpegDir\LICENSE" -Destination "$stage\FFmpeg-License.txt" -Force
    Copy-Item -LiteralPath "$FFmpegDir\README.txt" -Destination "$stage\FFmpeg-Readme.txt" -Force
    $manifest = Get-Content -Raw -Encoding UTF8 extension\manifest.json | ConvertFrom-Json
    $files = @('manifest.json','save.js','save.html','source.js','context.js',$manifest.background.service_worker) + $manifest.content_scripts.js
    foreach ($file in ($files | Sort-Object -Unique)) {
        Copy-Item -LiteralPath "extension\$file" -Destination $ext -Force
    }
    $save = [IO.File]::ReadAllText("$ext\save.js").Replace('"local.chunklark"', '"local.chunklark.installed"')
    [IO.File]::WriteAllText("$ext\save.js", $save, [Text.UTF8Encoding]::new($false))
    & "$PSScriptRoot\icon.ps1" "$stage\chunklark.ico"
    & $Compiler /Q "/DVersion=$version" "$PSScriptRoot\Chunklark.iss"
    if ($LASTEXITCODE) { throw 'Installer compilation failed' }
    Get-FileHash "$root\target\dist\Chunklark-Setup-$version-x64.exe"
} finally {
    $env:RUSTFLAGS = $oldFlags
    Pop-Location
}
