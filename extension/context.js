// Match the browser's actual media requests by document. Never read or
// forward Cookie, Authorization, arbitrary custom headers, or request bodies.
const observed = new Map();
const mediaPath = /\.(?:m3u8?|mpd|m4s|ts|mp4|webm|m4a)(?:$|[?#])/i;
const filter = {urls:["http://*/*","https://*/*"],types:["media","xmlhttprequest","other"]};

chrome.webRequest.onSendHeaders.addListener(event=>{
  if(event.tabId<0 || !event.documentId || event.method!=="GET")return;
  if(event.type!=="media"&&!mediaPath.test(event.url))return;
  const take=name=>event.requestHeaders.find(h=>h.name.toLowerCase()===name)?.value||"";
  const headers={agent:take("user-agent"),accept:take("accept"),language:take("accept-language")};
  const origin=take("origin");
  if(origin && origin===event.initiator)headers.origin=origin;
  const ref=take("referer");
  if(ref && /^https?:\/\//i.test(ref)){
    const page=new URL(ref);
    page.search=page.hash=page.username=page.password="";
    headers.referer=page.href;
  }
  const key=event.documentId;
  if(!observed.has(key))observed.set(key,new Map());
  const entries=observed.get(key);
  entries.set(event.url,{headers,time:Date.now()});
  if(entries.size>100)entries.delete(entries.keys().next().value);
  if(observed.size>50)observed.delete(observed.keys().next().value);
},filter,["requestHeaders","extraHeaders"]);

chrome.tabs.onRemoved.addListener(()=>prune());
function prune(){
  for(const [doc,entries] of observed){
    for(const [url,entry] of entries)if(Date.now()-entry.time>600000)entries.delete(url);
    if(!entries.size)observed.delete(doc);
  }
}

function mediaHeaders(sender,url){
  const entries=observed.get(sender.documentId);
  const exact=entries?.get(url);
  if(exact)return exact.headers;
  const origin=new URL(url).origin;
  for(const [link,entry] of entries||[]){
    if(new URL(link).origin===origin)return entry.headers;
  }
  return {agent:navigator.userAgent};
}

// Only accept browser reads for the selected URL or media files in its directory.
// The extension keeps the key private. Only the separate ticket opens the dialog.
async function handoff(dashboard,items,headers){
  const key=crypto.randomUUID(),ticket=crypto.randomUUID();
  const roots=items.map(([url])=>new URL(url));
  async function post(route,body,extra={}){
    const response=await fetch(dashboard+"/bridge/"+route,{
      method:"POST",redirect:"error",credentials:"omit",cache:"no-store",
      headers:{"X-Bridge":key,...extra},body,signal:AbortSignal.timeout(30000)
    });
    if(!response.ok)throw Error("Browser session unavailable");
    return response.json();
  }
  await post("start",JSON.stringify({items,headers,ticket}));
  async function respond({url,id,limit}){
    let body=new Uint8Array();
    try{
      const target=new URL(url);
      if(target.username||target.password||!/^https?:$/.test(target.protocol))throw Error();
      const allowed=roots.some(root=>root.href===target.href||
        (root.origin===target.origin&&mediaPath.test(target.pathname)&&
         target.pathname.startsWith(new URL(".",root).pathname)));
      if(!allowed)throw Error();
      // Chrome selects matching cookies, including their path and expiry rules.
      const result=await fetch(target.href,{credentials:"include",redirect:"error",
        cache:"no-store",signal:AbortSignal.timeout(25000)});
      if(result.status!==200||!result.body||Number(result.headers.get("content-length"))>limit)throw Error();
      const mime=result.headers.get("content-type")||"";
      if(/html|json|javascript/i.test(mime)){await result.body.cancel();throw Error()}
      const reader=result.body.getReader(),chunks=[];
      let length=0;
      for(;;){
        const {value,done}=await reader.read();
        if(done)break;
        length+=value.byteLength;
        if(length>limit){await reader.cancel();throw Error()}
        chunks.push(value);
      }
      body=new Blob(chunks);
    }catch{ /* Empty response tells Rust to keep the original failure. */ }
    await post("reply",body,{"X-Request":String(id)});
  }
  async function service(){
    const expires=Date.now()+10*60000;
    const deadline=Date.now()+2*60*60000;
    for(;;){
      const {tasks,started,finished}=await post("poll","");
      if(finished)return;
      if(Date.now()>deadline||(!started&&Date.now()>expires))return;
      for(const task of tasks)respond(task).catch(()=>{});
      await new Promise(resolve=>setTimeout(resolve,started?400:1200));
    }
  }
  service().catch(()=>{});
  await chrome.tabs.create({url:dashboard+"/#session="+ticket});
}

// Keep extensionless manifests discoverable even after Resource Timing fills up.
chrome.webRequest.onHeadersReceived.addListener(event=>{
  if(event.tabId<0||!event.documentId||event.statusCode!==200)return;
  const mime=event.responseHeaders?.find(h=>h.name.toLowerCase()==="content-type")?.value;
  const kind=manifestType(event.url,mime);
  if(kind)chrome.tabs.sendMessage(event.tabId,{type:"playlist",url:event.url,kind},
    {documentId:event.documentId}).catch(()=>{});
},filter,["responseHeaders"]);
