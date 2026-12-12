"""Edge feed regression. Run after cargo build --bin dashboard."""
import http.server
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import threading
from playwright.sync_api import sync_playwright, expect

with tempfile.TemporaryDirectory() as directory, sync_playwright() as p:
    root = Path(directory)
    extension = shutil.copytree("extension", root/"extension")
    worker = extension/"worker.js"
    worker.write_text(worker.read_text(encoding="utf8").replace("47821", "47822"), encoding="utf8")
    for index, clip in enumerate(["first", "second", "third"]):
        folder = root/clip
        folder.mkdir()
        (folder/"master.m3u8").write_text("#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=800000,RESOLUTION=640x360\nvideo.m3u8\n")
        (folder/"video.m3u8").write_text(f"#EXTM3U\n#EXTINF:{10+index},\n0.ts\n#EXT-X-ENDLIST\n")
    class Handler(http.server.SimpleHTTPRequestHandler):
        def __init__(self,*args):
            super().__init__(*args,directory=directory)
    server=http.server.ThreadingHTTPServer(("127.0.0.1",0),Handler)
    threading.Thread(target=server.serve_forever,daemon=True).start()
    base=f"http://127.0.0.1:{server.server_port}/"
    app=subprocess.Popen(["target/debug/dashboard.exe"],env={**os.environ,"CHUNKLARK_DIR":str(root/"out"),"CHUNKLARK_PORT":"47822"})
    try:
        browser=p.chromium.launch_persistent_context("",channel="msedge",headless=True,
            args=[f"--disable-extensions-except={extension}",f"--load-extension={extension}"])
        assert app.poll() is None
        browser.set_default_timeout(4500)
        page=browser.pages[0]
        page.goto(base)
        page.evaluate("""document.body.innerHTML='<video width="480" height="270" data-src="first/master.m3u8"></video><div style="height:800px"></div><video width="480" height="270" data-src="second/master.m3u8"></video><div style="height:800px"></div>'""")
        page.evaluate("""() => {
          document.title="Unrelated feed title";
          const [one,two]=document.querySelectorAll("video");
          const article=document.createElement("article");
          one.before(article);
          article.append(one);
          article.insertAdjacentHTML("beforeend","<h2>First: episode / morning?</h2>");
          two.title="Second episode";
        }""")
        page.wait_for_timeout(700)
        def load(path):
            page.evaluate("path=>fetch(path).then(r=>r.text())",path)
            page.wait_for_timeout(400)
        def hover():
            page.mouse.move(550,160)
            page.mouse.move(100,100)
            page.wait_for_timeout(450)
        def check(expected,filename=None):
            page.mouse.click(410,34)
            page.wait_for_timeout(500)
            with browser.expect_page() as opened:
                page.mouse.click(315,119)
            tab=opened.value
            expect(tab.locator("#url")).to_have_value(base+expected)
            if filename: expect(tab.locator("#name")).to_have_value(filename)
            expect(tab.locator("#sources select option")).to_have_count(1)
            tab.close()
            page.bring_to_front()
        load("first/master.m3u8")
        hover()
        # A later transparent page overlay at maximum z-index must lose hit testing.
        page.evaluate("""() => {
          const ad=document.createElement("div");
          ad.id="ad";
          ad.style.cssText="position:fixed;inset:0;z-index:2147483647;opacity:0";
          document.documentElement.append(ad);
          window.adHits=0;
          for(const type of ["pointerdown","mousedown","mouseup","pointerup","click"]){
            window.addEventListener(type,()=>window.adHits++,true);
          }
        }""")
        load("second/master.m3u8")
        check("first/video.m3u8","First episode morning.mp4")
        assert page.evaluate("window.adHits")==0
        page.mouse.click(550,160)
        assert page.evaluate("window.adHits")>0
        page.evaluate("document.querySelector('#ad').remove()")
        page.evaluate("scrollTo(0,document.querySelectorAll('video')[1].offsetTop-8)")
        hover()
        check("second/video.m3u8","Second episode.mp4")
        page.evaluate("scrollTo(0,0); document.querySelector('video').dataset.src='third/master.m3u8'")
        hover()
        page.evaluate("document.querySelector('h2').textContent='Third episode'")
        check("third/video.m3u8","Third episode.mp4")
        page.evaluate("document.querySelector('h2').textContent='First episode morning'")
        # Without player metadata there must be no automatic choice.
        page.evaluate("delete document.querySelector('video').dataset.src")
        hover()
        def overlay_text():
            session=browser.new_cdp_session(page)
            try:
                tree=session.send("Accessibility.getFullAXTree")
                return [node.get("name",{}).get("value","") for node in tree["nodes"]]
            finally:
                session.detach()
        assert "Download" in overlay_text()
        page.mouse.click(410,34)
        page.wait_for_timeout(400)
        assert len(browser.pages)==1
        assert any("No download source" in text for text in overlay_text())
        load("third/master.m3u8")
        page.mouse.click(315,119)
        assert len(browser.pages)==1
        page.evaluate("document.querySelector('video').dataset.src='first/master.m3u8'")
        hover()
        page.mouse.click(410,34)
        page.wait_for_timeout(500)
        page.mouse.move(315,119)
        page.mouse.down()
        page.evaluate("document.querySelector('video').dataset.src='second/master.m3u8'")
        page.wait_for_timeout(100)
        page.mouse.up()
        page.wait_for_timeout(300)
        assert len(browser.pages)==1
        page.evaluate("""() => {
          const video=document.querySelector("video");
          video.style.pointerEvents="none";
          delete video.dataset.src;
          video.src=URL.createObjectURL(new MediaSource());
        }""")
        hover()
        assert "Download" in overlay_text()
        page.evaluate("document.querySelector('video').dataset.hls='first/master.m3u8'")
        page.wait_for_timeout(300)
        check("first/video.m3u8","First episode morning.mp4")
        # Match only the observed variant with the visible blob's duration.
        page.evaluate("""async () => {
          const video=document.querySelector("video");
          delete video.dataset.hls;
          const media=new MediaSource();
          video.src=URL.createObjectURL(media);
          await new Promise(resolve=>media.addEventListener("sourceopen",resolve,{once:true}));
          media.duration=10;
        }""")
        load("first/video.m3u8")
        load("second/video.m3u8")
        hover()
        check("first/video.m3u8","First episode morning.mp4")
        (root/"other.m3u8").write_text("#EXTM3U\n#EXTINF:10,\nother.ts\n#EXT-X-ENDLIST\n")
        load("other.m3u8")
        hover()
        page.mouse.click(410,34)
        page.wait_for_timeout(600)
        assert any("No download source" in text for text in overlay_text())
        browser.close()
    finally:
        app.terminate()
        app.wait()
        server.shutdown()
