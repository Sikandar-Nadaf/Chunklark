# Build the Windows installer

Use Windows x64 with Rust, [Inno Setup 7](https://jrsoftware.org/inno-setup/downloads) and a [Gyan static FFmpeg build](https://www.gyan.dev/ffmpeg/builds/). Keep the extracted FFmpeg folder intact so the installer can include its license and build information.

From the repository root run the following in Windows PowerShell.

```powershell
.\installer\build.ps1
```

If automatic detection fails, pass `-Compiler` with the path to `ISCC.exe` and `-FFmpegDir` with the folder containing `bin\ffmpeg.exe`, `LICENSE` and `README.txt`.

Both Rust executables link the MSVC runtime statically. The installer is in `target\dist`. Its version comes from Cargo.toml. Builds are unsigned. Before public distribution, review the bundled FFmpeg license and arrange corresponding source access for the exact build and its dependencies.

## Test

On a disposable Windows account without an installed copy, run the following with the path to your build.

```powershell
.\installer\smoke-test.ps1 -Installer .\target\dist\Chunklark-Setup-0.1.0-x64.exe
```

The test installs under the temporary directory, checks Chrome and Edge host registrations, launches the tray dashboard on port 47839, verifies MP3 conversion with only Windows directories on PATH, and uninstalls the test copy. It uses a separate download directory. Check the interactive wizard, shortcuts and browser extension manually before releasing.
