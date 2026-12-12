"""Check the overlay selection, output height and PNG skipping without touching user jobs."""
import http.server
import os
import shutil
import subprocess
import tempfile
import threading
from pathlib import Path
from playwright.sync_api import sync_playwright, expect

with tempfile.TemporaryDirectory() as folder, sync_playwright() as p:
    root = Path(folder)
    extension = shutil.copytree("extension", root/"extension")
    worker = extension/"worker.js"
    worker.write_text(worker.read_text(encoding="utf-8-sig").replace("47821","47822"), encoding="utf8")
    def ffmpeg(*args):
        subprocess.run(["ffmpeg","-v","error","-xerror",*args],check=True,cwd=root)
    for name, size in [("high","640x360"),("low","320x180")]:
        ffmpeg("-f","lavfi","-i","testsrc2=size="+size+":rate=15","-t","3","-g","15","-hls_time","1",name+".m3u8")
    (root/"master.m3u8").write_text("#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=800000,RESOLUTION=640x360\nhigh.m3u8\n#EXT-X-STREAM-INF:BANDWIDTH=300000,RESOLUTION=320x180\nlow.m3u8\n")
    (root/"low1.ts").write_bytes(bytes.fromhex("89504e470d0a1a0a")+bytes(62))
    ffmpeg("-f","lavfi","-i","testsrc2=size=640x360:rate=15","-t","2","-map","0:v","-map","0:v","-s:v:1","320x180","-b:v:0","800k","-b:v:1","300k","-g","15","-seg_duration","1","-f","dash","dash.mpd")
    ffmpeg("-f","lavfi","-i","testsrc2=size=320x180:rate=15","-f","lavfi","-i","sine=frequency=440","-t","1","private.mp4")
    requests=[]
    authenticated=[]
    referers=[]
    class Handler(http.server.SimpleHTTPRequestHandler):
        def __init__(self,*args):
            super().__init__(*args,directory=folder)
        def do_GET(self):
            requests.append(self.path)
            if self.path=="/low.m3u8":
                referers.append(self.headers.get("Referer"))
                if self.headers.get("Referer")!=base or not self.headers.get("User-Agent","").startswith("Mozilla/"):
                    return self.send_error(403)
            if self.path in ("/low0.ts","/private.mp4"):
                if "test_session=localfixture" not in self.headers.get("Cookie",""):
                    return self.send_error(403)
                authenticated.append(self.path)
            super().do_GET()
    server=http.server.ThreadingHTTPServer(("127.0.0.1",0),Handler)
    base=f"http://127.0.0.1:{server.server_port}/"
    threading.Thread(target=server.serve_forever,daemon=True).start()
    app=subprocess.Popen(["target/debug/dashboard.exe"],env={**os.environ,"CHUNKLARK_DIR":str(root/"out"),"CHUNKLARK_PORT":"47822"})
    try:
        browser=p.chromium.launch_persistent_context("",channel="msedge",headless=True,
            args=[f"--disable-extensions-except={extension}",f"--load-extension={extension}"])
        assert app.poll() is None
        browser.set_default_timeout(5000)
        for name in ["master.m3u8","dash.mpd"]:
            page=browser.new_page()
            browser.add_cookies([{"name":"test_session","value":"localfixture","url":base,"httpOnly":True}])
            page.goto(base+"?private=secret")
            page.evaluate("""document.body.innerHTML='<video width="480" height="270"></video>'""")
            page.evaluate("""document.head.insertAdjacentHTML('beforeend','<meta property="og:title" content="Summer &amp; Winter">')""")
            page.wait_for_timeout(600)
            page.evaluate("name=>{document.querySelector('video').dataset.src=name;return fetch(name).then(r=>r.text())}",name)
            page.mouse.move(100,100)
            page.wait_for_timeout(750)
            page.mouse.click(450,34)
            page.wait_for_timeout(200)
            page.screenshot(path="target/choice.png",clip={"x":0,"y":0,"width":500,"height":290})
            with browser.expect_page() as opened:
                page.mouse.click(340,152)
            tab=opened.value
            expect(tab.locator("#name")).to_have_value("Summer & Winter.mp4")
            if name=="dash.mpd":
                tab.locator("#name").fill("My edit.mp4")
            expect(tab.locator("#note")).to_contain_text("180p")
            tab.get_by_text("Start download").click()
            expect(tab.locator(".Done").first).to_be_visible()
            if name.startswith("master"):
                expect(tab.locator(".Done small")).to_contain_text("1 PNG")
                assert requests.count("/low1.ts")==1
                assert authenticated==["/low0.ts"] and referers==[base]
                history=(root/"out"/".parts"/"history.json").read_text()
                assert "localfixture" not in history and "private=secret" not in history
                assert "Mozilla/" not in history and tab.url=="http://127.0.0.1:47822/"
            else:
                expect(tab.locator(".Done")).to_have_count(2)
            video=root/"out"/tab.locator(".Done b").first.inner_text()
            assert video.name==("My edit.mp4" if name=="dash.mpd" else "Summer & Winter.mp4")
            height=subprocess.check_output(["ffprobe","-v","error","-show_entries","stream=height","-of","csv=p=0",video])
            assert height.strip()==b"180", height
            ffmpeg("-i",str(video),"-f","null","-")
            tab.close()
            page.close()
        page=browser.new_page()
        page.goto(base)
        page.evaluate("""document.body.innerHTML='<video width="480" height="270" src="private.mp4"></video>'""")
        page.wait_for_timeout(600)
        page.mouse.move(80,100)
        page.wait_for_timeout(300)
        page.mouse.click(410,34)
        page.wait_for_timeout(500)
        with browser.expect_page() as opened:
            page.mouse.click(330,119)
        tab=opened.value
        expect(tab.locator("#url")).to_have_value(base+"private.mp4")
        tab.get_by_text("Start download").click()
        expect(tab.locator(".Done")).to_have_count(3)
        assert (root/"out"/"private.mp4").read_bytes()==(root/"private.mp4").read_bytes()
        tab.close()
        page.bring_to_front()
        page.mouse.move(550,100)
        page.mouse.move(90,100)
        page.mouse.click(410,34)
        page.wait_for_timeout(350)
        with browser.expect_page() as opened:
            page.mouse.click(330,160)
        tab=opened.value
        expect(tab.locator("#note")).to_contain_text("Audio only")
        tab.get_by_text("Start download").click()
        expect(tab.locator(".Done")).to_have_count(4)
        audio=next((root/"out").glob("*.mp3"))
        assert subprocess.check_output(["ffprobe","-v","error","-show_entries","stream=codec_name","-of","csv=p=0",audio]).strip()==b"mp3"
        browser.close()
    finally:
        app.terminate()
        app.wait()
        server.shutdown()
