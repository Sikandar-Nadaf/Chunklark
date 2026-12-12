"""Run after cargo build --bin dashboard. Uses an isolated local port."""
import http.server
import os
from pathlib import Path
import subprocess
import tempfile
import threading
import time

from playwright.sync_api import expect, sync_playwright


with tempfile.TemporaryDirectory() as tmp, sync_playwright() as playwright:
    root = Path(tmp)
    subprocess.run(["ffmpeg", "-v", "error", "-f", "lavfi", "-i",
                    "testsrc2=size=480x270:rate=15", "-t", "8", "-g", "15",
                    "-hls_time", "1", "-hls_list_size", "0", "Valley.m3u8"],
                   cwd=root, check=True)

    class Fixture(http.server.SimpleHTTPRequestHandler):
        failed = False

        def __init__(self, *args):
            super().__init__(*args, directory=tmp)

        def do_GET(self):
            if not self.path.endswith(".ts"):
                return super().do_GET()
            if self.path=="/missing.ts":
                return self.send_error(404)
            index = int(self.path[-4])
            if index == 3 and not Fixture.failed:
                Fixture.failed = True
                return self.send_error(404)
            data = (root / self.path[1:]).read_bytes()
            self.send_response(200)
            self.send_header("Content-Length", str(len(data)))
            self.end_headers()
            split = len(data) * (index + 1) // 10
            time.sleep(.25)
            self.wfile.write(data[:split])
            time.sleep(2 if index % 2 else 2.6)
            self.wfile.write(data[split:])

    fixture = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Fixture)
    threading.Thread(target=fixture.serve_forever, daemon=True).start()
    app = subprocess.Popen(["target/debug/dashboard.exe"], env={
        **os.environ, "CHUNKLARK_DIR": str(root / "output"), "CHUNKLARK_PORT": "47822"
    })
    try:
        browser = playwright.chromium.launch(channel="msedge", headless=True)
        page = browser.new_page()
        assert app.poll() is None
        page.goto("http://127.0.0.1:47822/")
        page.get_by_text("New download").click()
        page.locator("#url").fill(f"http://127.0.0.1:{fixture.server_port}/Valley.m3u8")
        page.get_by_text("Start download").click()
        bars = page.locator(".track progress")
        expect(bars).to_have_count(8)
        expect(page.locator(".working")).to_have_count(7)
        expect(page.locator(".retry")).to_have_count(1)
        page.wait_for_function("() => document.querySelector('progress')?.value > 0")
        values = bars.evaluate_all("els => els.map(el=>el.value)")
        assert 0 < values[0] < values[-1] < 1 and values[3] == 0, values
        assert int(page.locator(".percent").inner_text().rstrip("%")) > 0
        page.locator("main").screenshot(path="target/parallel.png")
        expect(page.locator(".Done")).to_have_count(1, timeout=12000)
        (root/"Gaps.m3u8").write_text((root/"Valley.m3u8").read_text().replace("Valley3.ts","missing.ts"))
        page.get_by_text("New download").click()
        page.locator("#url").fill(f"http://127.0.0.1:{fixture.server_port}/Gaps.m3u8")
        page.get_by_text("Start download").click()
        expect(page.locator(".partial .badge")).to_have_text("Partial",timeout=28000)
        expect(page.locator(".partial small")).to_contain_text("1 unavailable")
        output=root/"output"/"Gaps.partial.mp4"
        subprocess.run(["ffmpeg","-v","error","-xerror","-i",str(output),"-f","null","-"],check=True)
        assert len([p for p in (root/"output"/".parts").glob("*/*") if p.name.isdigit()])==7
        browser.close()
    finally:
        app.terminate()
        app.wait()
        fixture.shutdown()
