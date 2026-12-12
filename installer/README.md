# Build the Windows installer

Use Windows x64 with Rust, [Inno Setup 7](https://jrsoftware.org/inno-setup/downloads) and a [Gyan static FFmpeg build](https://www.gyan.dev/ffmpeg/builds/). Keep the extracted FFmpeg folder intact so the installer can include its license and build information.

From the repository root run the following in Windows PowerShell.

```powershell
.\installer\build.ps1
```

If automatic detection fails, pass `-Compiler` with the path to `ISCC.exe` and `-FFmpegDir` with the folder containing `bin\ffmpeg.exe`, `LICENSE` and `README.txt`.

Both Rust executables link the MSVC runtime statically. The installer is in `target\dist`. Its version comes from Cargo.toml. Builds are unsigned. Before public distribution, review the bundled FFmpeg license and arrange corresponding source access for the exact build and its dependencies.

## Versioning

Run `.\installer\version.ps1 check` to print the release version. Before a release, run one of these commands from the repository root.

| Command | Use for | Example |
| --- | --- | --- |
| `.\installer\version.ps1 patch` | Bug fixes | 0.9.0 to 0.9.1 |
| `.\installer\version.ps1 minor` | New features | 0.9.0 to 0.10.0 |
| `.\installer\version.ps1 major` | Breaking changes | 0.9.0 to 1.0.0 |

The script updates Cargo.toml, Cargo.lock and the extension manifest together. The installer build checks they agree. Rebuild to update the dashboard footer, tray tooltip and Windows installer metadata. Version bumps leave Git commits and tags to you.

## Test

On a disposable Windows account without an installed copy, run the following with the path to your build.

```powershell
$version = .\installer\version.ps1 check
.\installer\smoke-test.ps1 -Installer ".\target\dist\Chunklark-Setup-$version-x64.exe"
```

The test installs under the temporary directory, checks Chrome and Edge host registrations, launches the tray dashboard on port 47839, verifies MP3 conversion with only Windows directories on PATH, and uninstalls the test copy. It uses a separate download directory. Check the interactive wizard, shortcuts and browser extension manually before releasing.
