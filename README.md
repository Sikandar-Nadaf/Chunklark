# Chunklark

Chunklark is a local video download manager for Windows. Choose a video quality in Chrome or Edge, then track and manage downloads in your browser.

## Get started

Install Rust and FFmpeg, then run these commands in PowerShell from the project folder.

```powershell
cargo build
.\install-host.ps1
cargo run
```

Keep the terminal open while using Chunklark.

1. Open `chrome://extensions` or `edge://extensions` and enable **Developer mode**.
2. Click **Load unpacked** and select the `extension` folder.
3. Refresh the video page, hover over the video, and click **Download**.

Open the [local dashboard](http://127.0.0.1:47821/) to view progress, pause downloads, or find saved videos.
