# Fetchly

## Local dashboard

Run `cargo run` and open http://127.0.0.1:47821/. Keep the Rust process running. Closing a tab does not pause dashboard downloads. Rebuild the dashboard when changing the embedded web assets. The extension uses this dashboard when available and falls back to its standalone flow when offline.

**New download** accepts a direct file link, HLS playlist, or static DASH manifest. Browse selects a folder using Windows. Save queues a video for later. Start download transfers it immediately. Clear done removes finished rows and leaves files intact. Resume after an application restart is manual. Direct files restart unless the server supplies a strong ETag and honors byte ranges.

Direct files of at least 2 MiB automatically use up to eight parallel parts when the server advertises byte ranges, provides a strong ETag and returns a known length without content encoding. Each part has its own progress bar. Pausing keeps partial files for resume. If a range response fails validation, the downloader continues the original transfer on one connection. Run python test_files.py after building the dashboard to check parallel downloads, resume and fallback.

The dashboard binds only to IPv4 loopback. History is stored in `.parts/history.json` under the default output folder. Unfinished entries include source URLs, which may contain signed parameters. Keep this folder private. The local API requires same-origin JSON requests. The service is intended for a single-user machine.

The embedded interface lives in `web/`. The HTTP routes and job manager live in `src/bin/dashboard/`. They share the Rust library with the standalone native host. Run `python test_dashboard.py` with the dashboard stopped to test through Edge.

## Windows development setup

Install Rust and FFmpeg on PATH. From the project folder in PowerShell run

    cargo build
    .\install-host.ps1

Load the extension folder unpacked in Edge or Chrome. Reload it after changing browser code, then refresh the video page. The installer registers the debug executable for the current user. Rebuild after Rust changes. Run the installer again after moving the repository or cleaning target. If the browser reports an origin mismatch, pass the unpacked extension ID using -ExtensionId.

In standalone mode, choose Download stream, pick a playlist and click Download. Keep the progress tab open. Pause waits for outstanding requests. Click Download again to resume. The default destination is %USERPROFILE%\Downloads\Fetchly. Existing installations retain Downloads\Downloader when it contains .parts. Set FETCHLY_DIR before launching the browser to override it.

## Module boundaries

- extension detects manifests and displays progress. Direct files use the Rust dashboard or the browser download API when offline.
- src/main.rs translates native messaging frames into library calls. Each port runs one job.
- src/lib.rs exposes download with an output path, cancellation flag and progress callback. Run this blocking call off the UI thread.
- playlist.rs resolves HLS and dispatches DASH to dash.rs. New segmented formats can produce the same ordered Plan.
- queue.rs distributes indices across up to eight workers. The library refreshes playlists and retries failed indices after 1, 2, 4 and 8 seconds.
- http.rs owns HTTP limits and connection pooling. No browser cookies are copied.
- storage.rs locks each job and atomically publishes validated parts. Resume requires identical source and ordered segment URLs. Expired URLs may start a new cache. Incomplete parts remain under .parts until resumed or manually removed.
- media.rs checks segment structure and invokes FFmpeg to remux without re-encoding. Allow disk space for parts, assembled input and output. Final publication uses a hard link on the same volume.

Supports finite unencrypted HLS with TS or fMP4 and static single-period MP4 DASH with explicit SegmentTimeline. Separate audio tracks, live streams, byte ranges and protected media are unsupported.

## Tests

Run cargo test and cargo clippy --all-targets. With the dashboard stopped and Edge, Python Playwright, FFmpeg and the host installed, run python test_streams.py. It serves synthetic fixtures on loopback, simulates missing segments and PNG responses, checks resume request counts and decodes each output.

The dashboard divides segmented transfers into up to eight sections. Section 1 tracks parts 1, 9, 17 and so on. Each section includes partial transfers with known sizes. Amber background indicates a pending retry. Run python test_parallel.py for the isolated eight-part Edge test.
Hover over a video and click **Download** to select a direct source, HLS variant or DASH representation. The menu prefers sources declared by that player. For blob videos it checks recent HLS and DASH playlists in the same document for a unique duration match. This is a heuristic. Live streams and ambiguous matches may have no options. Hover over a row for its filename. Sizes marked with an approximation sign use the bitrate and duration. **Audio only** requires an audio track and FFmpeg with libmp3lame to create a 192 kbps MP3.

Run python test_feed.py for scrolling and source changes. Small PNG placeholders (up to 1024 bytes) are omitted from media segments without retries. A completed job reports the skipped count because gaps can remain. Initialization files and other errors still require valid data. Run python test_quality.py for the Edge resolution and placeholder test.

## Browser request context

Reload the unpacked extension after updates, refresh the video page and launch a new download from the overlay. The extension sends the local dashboard a short-lived handoff. Captured User-Agent, Accept, Accept-Language, Origin and a referrer stripped of query and fragment are applied only to the selected media origin. They are not included in history. Unfinished source URLs can still contain signed parameters.

For HTTP 401, 403, 404 and some unexpected HTML responses, the running dashboard can request a browser fetch of the selected file or same-origin media in its directory. Chrome or Edge applies its own cookie rules. The extension does not export cookies or Authorization headers. Session assistance requires the browser and extension to stay running. It expires after two hours or when the job completes. Media responses through this fallback are limited to 64 MiB each, playlists to 4 MiB. Normal direct Rust transfers do not have this cap. The standalone native host receives metadata only. Manually pasted links and jobs restored from disk do not have a browser session.

Run python test_quality.py for local cookie-protected direct files, playlist headers, segment fallback and resolution checks. Cargo tests cover cross-origin redirect isolation.
After automatic retries, HTTP 404 and 410 media segments can be skipped. The dashboard marks the output Partial and reports skipped parts. The downloader retains validated segments for partial jobs. A missing MP4 initialization segment, no usable media, or other failures still stop assembly. Run python test_parallel.py to verify both transient and persistent 404 handling.


## Download other files

Reload the unpacked extension and right-click an HTTP or HTTPS link, image, audio clip or video. Choose **Download with Fetchly** to open the dashboard dialog. A linked thumbnail targets the link. Direct transfers use the browser save dialog if the local service is offline. Links that rely on page JavaScript or blob URLs may not expose a downloadable address.

The Direct option saves files without conversion. The dashboard suggests a name from the URL and accepts safe Content-Disposition filenames. Editing the name overrides server suggestions. Existing files are preserved using numbered copies. Run python test_files.py with the dashboard built to exercise menu registration and the download handler in Edge.
