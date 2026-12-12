"""Exercise the installed Edge menu handler and the local dashboard on a test port."""
import http.server
import io
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import threading
import time
import zipfile
from playwright.sync_api import expect, sync_playwright

with tempfile.TemporaryDirectory() as directory, sync_playwright() as p:
    root=Path(directory)
    output=root/"out"
    extension=shutil.copytree("extension",root/"extension")
    worker=extension/"worker.js"
    worker.write_text(worker.read_text(encoding="utf8").replace("47821","47822"),encoding="utf8")
    buf=io.BytesIO()
    with zipfile.ZipFile(buf,"w") as archive:
        archive.writestr("Hello.txt","Hello")
    (root/"Archive.zip").write_bytes(buf.getvalue())
    (root/"get").write_bytes(b"%PDF-1.4\n%%EOF")
    (root/"icon.png").write_bytes(bytes.fromhex("89504e470d0a1a0a")+bytes(64))
    (root/"note.txt").write_bytes(b"ok")

    payload=os.urandom(8*1024*1024+123)
    requests=[]
    class Handler(http.server.SimpleHTTPRequestHandler):
        def __init__(self,*args):
            super().__init__(*args,directory=directory)
        def do_GET(self):
            path=self.path.split("?")[0]
            if path not in ["/parts.bin","/invalid.bin","/weak.bin"]:
                return super().do_GET()
            span=self.headers.get("Range")
            start,end=0,len(payload)-1
            if span:
                assert self.headers["If-Range"]=='"v1"'
                a,b=span[6:].split("-")
                start=int(a)
                if b:end=int(b)
            requests.append((path,start,end))
            self.send_response(206 if span else 200)
            self.send_header("Accept-Ranges","bytes")
            self.send_header("ETag",'W/"v1"' if path=="/weak.bin" else '"v1"')
            self.send_header("Content-Length",str(end-start+1))
            if span:
                offset=0 if path=="/invalid.bin" else start
                self.send_header("Content-Range",f"bytes {offset}-{end}/{len(payload)}")
            self.end_headers()
            try:
                for i in range(start,end+1,32768):
                    if path=="/parts.bin":time.sleep(.06)
                    self.wfile.write(payload[i:min(end+1,i+32768)])
            except (ConnectionResetError,ConnectionAbortedError,BrokenPipeError):
                pass
        def end_headers(self):
            if self.path.startswith("/get"):
                self.send_header("Content-Disposition","attachment; filename*=UTF-8''Project%20notes.pdf")
            super().end_headers()

    httpd=http.server.ThreadingHTTPServer(("127.0.0.1",0),Handler)
    threading.Thread(target=httpd.serve_forever,daemon=True).start()
    base=f"http://127.0.0.1:{httpd.server_port}/"
    app=subprocess.Popen(["target/debug/dashboard.exe"],env={**os.environ,"CHUNKLARK_DIR":str(output),"CHUNKLARK_PORT":"47822"})
    try:
        browser=p.chromium.launch_persistent_context("",channel="msedge",headless=True,
            args=[f"--disable-extensions-except={extension}",f"--load-extension={extension}"])
        assert app.poll() is None
        browser.set_default_timeout(6000)
        page=browser.pages[0]
        page.goto(base)
        page.wait_for_timeout(800)
        sw=browser.service_workers[0]
        assert sw.evaluate("""async () => {
          if (!chrome.contextMenus.onClicked.hasListener(downloadMenuItem)) return false;
          await chrome.contextMenus.update(menuId,{enabled:true});
          return true;
        }""")
        for i,(source,name,custom) in enumerate([
            ("Archive.zip","Archive.zip",False),
            ("Archive.zip","Archive (1).zip",False),
            ("get","Project notes.pdf",False),
            ("get","Renamed.pdf",True),
            ("icon.png","icon.png",False),
            ("note.txt","note.txt",False)
        ],1):
            key="srcUrl" if source=="icon.png" else "linkUrl"
            with browser.expect_page() as opened:
                sw.evaluate("info=>downloadMenuItem({menuItemId:menuId,...info},{})",{key:base+source+"?token=demo"})
            tab=opened.value
            expect(tab.locator("#name")).to_have_value(source)
            if custom:
                tab.locator("#name").fill(name)
            tab.get_by_text("Start download").click()
            expect(tab.locator(".Done")).to_have_count(i)
            assert (output/name).read_bytes()==(root/source).read_bytes()
            if os.name=="nt":
                assert "ZoneId=3" in Path(str(output/name)+":Zone.Identifier").read_text()
            tab.close()
        for i,name in enumerate(["parts.bin","invalid.bin","weak.bin"],7):
            requests.clear()
            with browser.expect_page() as opened:
                sw.evaluate("url=>downloadMenuItem({menuItemId:menuId,linkUrl:url},{})",base+name)
            tab=opened.value
            tab.get_by_text("Start download").click()
            if name=="parts.bin":
                bars=tab.locator(".track progress")
                expect(bars).to_have_count(8)
                tab.wait_for_function("Array.from(document.querySelectorAll('.track progress')).every(p=>p.value>0)")
                tab.locator('[title=Pause]').click()
                expect(tab.locator(".Paused")).to_have_count(1)
                assert len(requests)==8,requests
                tab.locator('[title=Resume]').click()
            expect(tab.locator(".Done")).to_have_count(i,timeout=10000)
            assert (output/name).read_bytes()==payload
            if name=="parts.bin":
                assert any(0<start<1048576 for _,start,end in requests)
                assert any(1048576+15<start<2097152 for _,start,end in requests)
            elif name=="weak.bin":assert len(requests)==1
            else:assert len(requests)>1
            tab.close()
        browser.close()
    finally:
        app.terminate()
        app.wait()
        httpd.shutdown()
