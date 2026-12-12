# Run from the project root with Playwright, Edge and FFmpeg installed.
import os, threading, http.server, pathlib, tempfile, subprocess
from playwright.sync_api import sync_playwright

with tempfile.TemporaryDirectory() as folder:
    os.environ["CHUNKLARK_DIR"]=folder
    p=sync_playwright().start()
    def ffmpeg(*args):
        subprocess.run(["ffmpeg","-loglevel","error","-xerror",*args],cwd=folder,check=True)
    for name, options in [
        ("ts.m3u8", ["-hls_time","1"]),
        ("frag.m3u8", ["-hls_time","1","-hls_segment_type","fmp4"]),
        ("test.mpd", ["-seg_duration","1","-f","dash"])
    ]:
        ffmpeg("-f","lavfi","-i","testsrc2=size=480x270:rate=15","-t","2","-g","15",*options,name)
    pathlib.Path(folder,"master.m3u8").write_text("#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=100000\nts.m3u8\n")
    root = pathlib.Path(folder)
    for part in root.glob("ts*.ts"):
        (root / ("tag-" + part.name)).write_bytes(b"ID3\x04\x00\x00\x00\x00\x00\x00" + part.read_bytes())
    (root / "tag.m3u8").write_text((root / "ts.m3u8").read_text().replace("\nts", "\ntag-ts"))
    init = root / "init.mp4"
    init.write_bytes(b"\x00\x00\x00\x08free" + init.read_bytes())
    (root / "resume.m3u8").write_text((root / "ts.m3u8").read_text().replace("ts1.ts","resume.ts"))
    (root / "resume.ts").write_bytes((root / "ts1.ts").read_bytes())
    attempts = {}
    class Handler(http.server.SimpleHTTPRequestHandler):
        def do_GET(self):
            attempts[self.path] = attempts.get(self.path, 0) + 1
            if self.path in ("/ts1.ts","/resume.ts") and attempts[self.path] == 1:
                return self.send_error(404)
            if self.path == "/ts0.ts" and attempts[self.path] == 1:
                self.send_response(200)
                self.end_headers()
                self.wfile.write(bytes.fromhex("89504e470d0a1a0a") + bytes(62))
                return
            super().do_GET()
        def __init__(self,*args):
            super().__init__(*args,directory=folder)
    server=http.server.ThreadingHTTPServer(("127.0.0.1",0),Handler)
    threading.Thread(target=server.serve_forever,daemon=True).start()
    path=pathlib.Path("extension").resolve()
    print("Launching Edge")
    c=p.chromium.launch_persistent_context("",channel="msedge",headless=True,timeout=12000,
        args=[f"--disable-extensions-except={path}",f"--load-extension={path}"])
    page=c.pages[0]
    page.goto(f"http://127.0.0.1:{server.server_port}/")
    page.evaluate("""document.body.innerHTML='<video width="480" height="270"></video>'""")
    page.wait_for_timeout(800)
    for name in ["master.m3u8","tag.m3u8","frag.m3u8","test.mpd","resume.m3u8"]:
        page.evaluate("name=>{document.querySelector('video').dataset.src=name;return fetch(name).then(r=>r.text())}",name)
        page.mouse.move(600,400)
        page.mouse.move(100,100)
        page.wait_for_timeout(400)
        page.mouse.click(410,34)
        page.wait_for_timeout(500)
        with c.expect_page(timeout=4000) as opened:
            page.mouse.click(330,119)
        tab=opened.value
        tab.wait_for_load_state()
        tab.wait_for_timeout(500)
        print(tab.locator("[role=status]").inner_text())
        assert tab.locator("select").input_value().endswith("ts.m3u8" if name=="master.m3u8" else name)
        tab.locator("button").first.click(timeout=4000)
        if name == "resume.m3u8":
            tab.get_by_text("Retry 1/4",exact=False).wait_for(timeout=5000)
            tab.get_by_text("Pause",exact=True).click()
            tab.get_by_text("Paused",exact=True).wait_for(timeout=5000)
            tab.locator("button").first.click()
        tab.locator("button:first-of-type:enabled").first.wait_for(timeout=30000)
        status = tab.locator("[role=status]").inner_text()
        print(status)
        assert status.startswith("Saved "), status
        output = pathlib.Path(status[6:].split(" (",1)[0])
        assert output.is_relative_to(root)
        ffmpeg("-i", str(output), "-f","null","-")
        tab.close()
    assert attempts["/ts0.ts"] == 2 and attempts["/ts1.ts"] == attempts["/resume.ts"] == 2
    c.close()
    p.stop()
    server.shutdown()

