"""Local Edge integration test. Run with the dashboard stopped."""
import os, threading, tempfile, subprocess, http.server, pathlib, time
from playwright.sync_api import sync_playwright, expect
from contextlib import contextmanager

@contextmanager
def dashboard(folder):
    app=subprocess.Popen(["target/debug/dashboard.exe"],env={**os.environ,"CHUNKLARK_DIR":str(folder)})
    try:
        time.sleep(.45)
        assert app.poll() is None, "Stop the existing dashboard before running this test"
        yield
    finally:
        app.terminate()
        app.wait()

with tempfile.TemporaryDirectory() as directory,sync_playwright() as p:
    root=pathlib.Path(directory)
    out=root/'output'
    for name in ['Coast.mp4','Forest.m3u8']:
        subprocess.run(['ffmpeg','-v','error','-f','lavfi','-i','testsrc2=size=480x270:rate=15','-t','3','-g','15','-hls_time','1',name],cwd=root,check=True)
    class Handler(http.server.SimpleHTTPRequestHandler):
        def __init__(self,*args):
            super().__init__(*args,directory=directory)
        def do_GET(self):
            if self.path.endswith('.ts'): time.sleep(1.4)
            super().do_GET()
    server=http.server.ThreadingHTTPServer(('127.0.0.1',0),Handler)
    threading.Thread(target=server.serve_forever,daemon=True).start()
    base=f'http://127.0.0.1:{server.server_port}/'
    address='http://127.0.0.1:47821/'
    path=pathlib.Path("extension").resolve()
    c=p.chromium.launch_persistent_context("",channel="msedge",headless=True,timeout=12000,
        args=[f"--disable-extensions-except={path}",f"--load-extension={path}"])
    c.set_default_timeout(6000)
    page=c.pages[0]
    with dashboard(out):
        page.goto(address)
        expect(page.locator('.empty')).to_be_visible()
        page.screenshot(path="target/empty.png")
        page.get_by_text('New download').click()
        page.locator('#url').fill(base+'Coast.mp4')
        expect(page.locator("#space")).to_contain_text("available")
        page.screenshot(path="target/modal.png")
        page.locator('#save').click()
        page.locator('[title=Start]').click()
        expect(page.locator('.Done')).to_have_count(1)
        assert (out/'Coast.mp4').read_bytes()==(root/'Coast.mp4').read_bytes()
        page.goto(base)
        page.evaluate("""document.body.innerHTML='<video width="480" height="270" data-src="Forest.m3u8"></video>'""")
        page.evaluate("fetch('Forest.m3u8').then(r=>r.text())")
        page.mouse.move(100,100)
        page.wait_for_timeout(400)
        page.mouse.click(410,34)
        page.wait_for_timeout(500)
        with c.expect_page() as opened:
            page.mouse.click(330,119)
        tab=opened.value
        expect(tab.locator('#url')).to_have_value(base+'Forest.m3u8')
        tab.get_by_text("Start download").click()
        expect(tab.locator(".Downloading")).to_have_count(1)
        tab.screenshot(path="target/list.png")
        tab.locator('[title=Pause]').click()
        expect(tab.locator(".Paused")).to_have_count(1)
        tab.locator('[title=Resume]').click()
        tab.close()
        page.goto(address)
        expect(page.locator('.Done')).to_have_count(2)
        assert (out/'Forest.mp4').is_file()
        page.get_by_text("New download").click()
        page.locator('#url').fill(base+'Retry.mp4')
        page.get_by_text('Start download').click()
        expect(page.locator('.Failed')).to_have_count(1)
        (root/'Retry.mp4').write_bytes((root/'Coast.mp4').read_bytes())
        page.locator('[title=Retry]').click()
        expect(page.locator('.Done')).to_have_count(3)
        page.locator('nav button').nth(1).click()
        expect(page.locator('article')).to_have_count(0)
    with dashboard(out):
        page.reload()
        expect(page.locator('.Done')).to_have_count(3)
        page.locator('#clear').click()
        expect(page.locator('.empty')).to_be_visible()
        assert (out/'Forest.mp4').is_file()
    c.close()
    server.shutdown()
