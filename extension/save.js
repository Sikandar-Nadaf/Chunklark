const select = document.querySelector("select");
const [save, pause] = document.querySelectorAll("button");
const statusLine = document.querySelector("[role=status]");
const progress = document.querySelector("progress");
let active,headers=[];

function finish(message) {
  const port = active;
  active = null;
  port?.disconnect();
  select.disabled = save.disabled = false;
  pause.hidden = true;
  statusLine.textContent = message;
}

save.onclick = () => {
  select.disabled = save.disabled = true;
  pause.hidden = false;
  pause.disabled = false;
  progress.value = 0;
  statusLine.textContent = "Loading playlist in Rust...";
  try {
    const port = chrome.runtime.connectNative("local.chunklark");
    active = port;
    port.onDisconnect.addListener(() => {
      const error = chrome.runtime.lastError?.message;
      if (active === port) finish(error || "Host disconnected. Start again to resume.");
    });
    port.onMessage.addListener(event => {
      if (active !== port) return;
      if (event.type === "complete") return finish("Saved " + event.path+(event.skipped?" ("+event.skipped+" skipped parts, possible gaps)":""));
      if (event.type === "error") return finish(event.message);
      progress.max = event.total;
      progress.value = event.done;
      statusLine.textContent = event.message + " (" + event.done + "/" + event.total + ")";
      if (event.done === event.total) pause.disabled = true;
    });
    port.postMessage({ url: select.value, audio:select.selectedOptions[0].dataset.audio==="true",direct:select.selectedOptions[0].dataset.kind==="direct", stem:select.selectedOptions[0].dataset.stem, headers:headers[select.selectedIndex]||{}, representation:select.selectedOptions[0].dataset.rep });
  } catch (error) {
    finish(error.message);
  }
};

pause.onclick = () => {
  pause.disabled = true;
  statusLine.textContent = "Pausing after in-flight requests...";
  active.postMessage({ type: "pause" });
};

async function start() {
  const key = location.hash.slice(1);
  const transfer=(await chrome.storage.session.get(key))[key];
  const items=transfer?.items||[];
  headers=transfer?.headers||[];
  await chrome.storage.session.remove(key);
  for (const [url, kind, rep, label, name,audio] of items) {
    const parsed = new URL(url);
    const option=new Option((label?label+" - ":"")+kind + " - " + parsed.host + parsed.pathname, url);
    option.dataset.kind=kind;
    option.dataset.audio=String(!!audio);
    if(name){
      option.dataset.stem=name.replace(/\.mp[34]$/i,"");
      option.text=name+" - "+option.text;
    }
    if(rep!=null)option.dataset.rep=rep;
    select.add(option);
  }
  save.disabled = !items.length;
  if (!items.length) statusLine.textContent = "Open the stream again from the video.";
}
start();
