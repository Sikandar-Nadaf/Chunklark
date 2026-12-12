importScripts("source.js","context.js");

const dashboard = "http://127.0.0.1:47821";

function suggestedName(title,url,kind){
  if(!title)return null;
  const extension=kind==="direct"
    ? new URL(url).pathname.match(/\.(mp4|webm|m4v|mov|mkv|avi|ogv)$/i)?.[0]||".mp4"
    : ".mp4";
  let stem=title.normalize("NFC").replace(/[\x00-\x1f\x7f-\x9f\u202a-\u202e\u2066-\u2069]/g,"")
    .replace(/[<>:"/\\|?*]+/g," ").replace(/\s+/g," ").trim()
    .replace(/\.(mp4|webm|m4v|mov|mkv|avi|ogv|mpd|m3u8?)$/i,"")
    .slice(0,150).replace(/[\ud800-\udbff]$/,"").replace(/[. ]+$/,"");
  if(!stem)return null;
  if(/^(con|prn|aux|nul|conin\$|conout\$|com[0-9\u00b9\u00b2\u00b3]|lpt[0-9\u00b9\u00b2\u00b3]) *(\.|$)/i.test(stem))stem="_"+stem;
  return stem+extension;
}

async function openDownload(message,sender) {
  const direct = message.type === "download" || message.type === "file";
  const url = message.type==="file" ? message.url : direct && directVideoUrl(message.url);
  if (direct && !url) return false;
  const sources = direct ? [[url,"direct",null,message.quality]] : message.items;
  const items=sources.map(([link,kind,rep,label])=>{
    const audio=!!message.audio;
    let name=suggestedName(message.title,link,kind);
    if(audio)name=(name||suggestedName(new URL(link).pathname.split("/").pop(),link,kind)||"audio.mp4").replace(/\.[^.]+$/,"")+".mp3";
    return [link,kind,rep,label,name,audio];
  });
  prune();
  const headers=items.map(([link])=>mediaHeaders(sender,link));
  let online = false;
  try {
    const health = await fetch(dashboard + "/health", {
      cache:"no-store", redirect:"error", signal:AbortSignal.timeout(1200)
    });
    online = health.ok && await health.text() === "downloader-v1";
  } catch { /* Use the standalone flow when the local dashboard is offline. */ }
  if (online) {
    await handoff(dashboard,items,headers);
  } else if (direct && !message.audio) {
    await chrome.downloads.download({url,saveAs:true,filename:items[0][4]||undefined});
  } else {
    const key = crypto.randomUUID();
    await chrome.storage.session.set({[key]:{items,headers}});
    await chrome.tabs.create({url:chrome.runtime.getURL("save.html#" + key)});
  }
  return true;
}

chrome.runtime.onMessage.addListener((message,sender,reply) => {
  if (sender.id !== chrome.runtime.id || !sender.tab ||
      !["download","streams"].includes(message?.type)) return;
  openDownload(message,sender).then(reply,()=>reply(false));
  return true;
});

// Size metadata can only be requested for a player's HTTP file.
chrome.runtime.onMessage.addListener((message,sender,reply)=>{
  if(sender.id!==chrome.runtime.id||!sender.tab||message.type!=="length")return;
  const url=directVideoUrl(message.url);
  if(!url)return;
  fetch(url,{method:"HEAD",credentials:"omit",redirect:"error",signal:AbortSignal.timeout(3500)})
    .then(response=>reply(response.ok&&!response.headers.get("content-type")?.includes("text/html")?
      Number(response.headers.get("content-length")):0)).catch(()=>reply(0));
  return true;
});

// Use the session only for playlists observed in the requesting document.
async function inspectManifest(url,kind,sender) {
  if(!/^https?:\/\//i.test(url))return null;
  const response=await fetch(url,{credentials:observed.get(sender.documentId)?.has(url)?"include":"omit",signal:AbortSignal.timeout(5000)});
  if(!response.ok||!response.body)return null;
  const reader=response.body.getReader();
  const decoder=new TextDecoder();
  let text="",length=0;
  for(;;){
    const {done,value}=await reader.read();
    if(done)break;
    length+=value.byteLength;
    if(length>4*1024*1024){await reader.cancel();return null}
    text+=decoder.decode(value,{stream:true});

  }
  text+=decoder.decode();
  if(kind==="HLS"&&text.includes("#EXTINF:")){
    const duration=text.includes("#EXT-X-ENDLIST")?
      [...text.matchAll(/^#EXTINF:([\d.]+)/gm)].reduce((sum,m)=>sum+Number(m[1]),0):0;
    return {url,base:response.url,kind,duration,text:""};
  }
  return {url,base:response.url,kind,text};
}

chrome.runtime.onMessage.addListener((message,sender,reply)=>{
  if(sender.id!==chrome.runtime.id||!sender.tab||message.type!=="inspect")return;
  inspectManifest(message.url,message.kind,sender).then(reply,()=>reply(null));
  return true;
});

const menuId="download-with-chunklark";
chrome.runtime.onInstalled.addListener(()=>{
  chrome.contextMenus.removeAll(()=>{
    chrome.contextMenus.create({
      id:menuId,
      title:"Download with Chunklark",
      contexts:["link","image","audio","video"],
      targetUrlPatterns:["http://*/*","https://*/*"]
    });
  });
});

async function downloadMenuItem(info,tab){
  if(info.menuItemId!==menuId)return;
  // On a linked thumbnail the link usually points at the original file.
  const url=[info.linkUrl,info.srcUrl].find(value=>/^https?:\/\//i.test(value));
  if(!url)return;
  const kind=manifestType(url);
  const message=kind?{type:"streams",items:[[url,kind]]}:{type:"file",url};
  if(tab?.id!=null){
    message.title=await chrome.tabs.sendMessage(tab.id,{type:"menuTitle",url},
      {frameId:info.frameId??0}).catch(()=>"");
  }
  return openDownload(message,{tab});
}
chrome.contextMenus.onClicked.addListener(downloadMenuItem);
