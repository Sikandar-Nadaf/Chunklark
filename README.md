# Chunklark

Chunklark is a local video download manager for Windows. Choose a video quality in Chrome or Edge, then manage downloads in your browser.

## Windows setup

Run the single Windows x64 setup file. It includes FFmpeg, the browser extension and the app runtime. Setup works offline and opens the extension folder when it finishes.

1. Open `chrome://extensions` or `edge://extensions` and enable **Developer mode**.
2. Click **Load unpacked** and select the `extension` folder.
3. Refresh the video page, hover over the video, and click **Download**.

Click the tray icon to open the [dashboard](http://127.0.0.1:47821/). Right-click it to quit.

## Build from source

Install Rust and FFmpeg. To [build the installer](installer/README.md), you'll also need Inno Setup. For development, run these commands in PowerShell and leave the terminal open.

```powershell
cargo build
.\install-host.ps1
cargo run
```

Load the repository's `extension` folder using the steps above.
