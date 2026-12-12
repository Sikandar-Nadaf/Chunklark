(() => {
  const host=document.createElement("div");
  host.style.cssText="all:initial!important;position:fixed!important;z-index:2147483647!important";
  // Manual popovers paint above all ordinary stacking contexts, even later
  // siblings with the same maximum z-index.
  if(host.showPopover)host.popover="manual";
  const root=host.attachShadow({mode:"closed"});
  root.innerHTML=`
    <style>
      :host::backdrop{background:transparent!important;pointer-events:none!important}
      *{box-sizing:border-box}
      section{display:flex;flex-direction:column;align-items:flex-end;gap:7px;
        font:13px/1.4 "Segoe UI",system-ui,sans-serif;color:#0a2024}
      button{display:flex;align-items:center;cursor:pointer;font:inherit;color:inherit;
        border:0;background:none;white-space:nowrap}
      button:focus-visible{outline:2px solid #36bc80;outline-offset:-2px}
      #trigger{background:#006736;color:white;font-weight:650;gap:8px;
        padding:0 16px;height:34px;border-radius:22px;box-shadow:0 3px 10px #00160938}
      #trigger:hover{background:#00572d}
      #trigger[aria-expanded=true] .arrow{transform:rotate(180deg)}
      svg{width:15px;height:15px;fill:none;stroke:currentColor;stroke-linecap:round;
        stroke-linejoin:round;stroke-width:2;flex:none}
      .arrow{width:13px;height:13px}
      #panel{width:252px;max-width:100%;background:white;border-radius:12px;padding:6px;
        border:1px solid #d2dfd5;box-shadow:0 6px 24px #0c161b33;overflow:auto;
        overscroll-behavior:contain;scrollbar-width:thin}
      [hidden]{display:none!important}
      header{margin:0 4px 3px;padding:7px 5px 8px;border-bottom:1px solid #d9e3db;
        font-size:12px;color:#243c43;overflow:hidden;text-overflow:ellipsis;white-space:nowrap}
      .row{width:100%;height:33px;gap:8px;padding:0 9px;border-radius:8px;font-weight:550}
      .row:hover,.row:focus-visible,.row.current{background:#e6f8e8;color:#006736}
      #panel:has(.row:hover) .current:not(:hover){background:transparent;color:inherit}
      .name{max-width:53%;overflow:hidden;text-overflow:ellipsis}
      .name small{font-size:11px;margin-left:7px;font-weight:400}
      .size{margin-left:auto;color:#354e55;font:11.5px Consolas,monospace}
      .format{padding:2px 7px;border-radius:12px;background:#e1f2e5;color:#175239;
        font-size:10px;font-weight:600}
      .audio{margin:4px 5px 0;padding-top:4px;border-top:1px solid #d9e3db}
      .audio .row{padding:0 4px}
      .audio svg{width:14px}
      p{font-size:12px;color:#52665d;padding:6px 9px;margin:0}
      .narrow .row{font-size:11px;gap:4px;padding:0 4px}
      .narrow .size{font-size:10px}
    </style>
    <section>
      <button id="trigger" aria-expanded="false" aria-controls="panel">
        <svg viewBox="0 0 24 24"><path d="M12 3v12m-5-5 5 5 5-5M4 16v4h16v-4"/></svg>
        <span>Download</span>
        <svg class="arrow" viewBox="0 0 16 16"><path d="m4 6 4 4 4-4"/></svg>
      </button>
      <div id="panel" hidden><header>Select quality</header><div id="rows"></div></div>
    </section>`;
  const get=id=>root.getElementById(id);
  const trigger=get("trigger"),panel=get("panel"),rows=get("rows");
  const heading=root.querySelector("header");
  const label=trigger.querySelector("span");
  let current,frame,pointer;
  function at(x,y){
    const layers=document.elementsFromPoint(x,y);
    const roots=[document];
    for(const el of layers){
      if(el instanceof HTMLVideoElement && visible(el))return el;
      if(el.shadowRoot)roots.unshift(el.shadowRoot);
    }
    // Custom controls commonly disable pointer events on the video itself.
    // Only use geometry when exactly one visible player contains the pointer.
    let match;
    for(const root of roots){
      for(const video of root.querySelectorAll("video")){
        const rect=video.getBoundingClientRect();
        if(x<rect.left||x>=rect.right||y<rect.top||y>=rect.bottom||!visible(video))continue;
        if(match)return;
        match=video;
      }
    }
    return match;
  }
  function inspect(inspected,url,kind){
    const cached=inspected.get(url);
    if(cached&&Date.now()-cached.time<60000)return cached.promise;
    const promise=chrome.runtime.sendMessage({type:"inspect",url,kind}).catch(()=>null);
    inspected.set(url,{time:Date.now(),promise});
    promise.then(data=>{if(!data)inspected.delete(url)});
    if(inspected.size>24)inspected.delete(inspected.keys().next().value);
    return promise;
  }
  function close(){
    panel.hidden=true;
    trigger.setAttribute("aria-expanded","false");
    rows.replaceChildren();
  }
  function hide(){
    cancelAnimationFrame(frame);
    current=null;
    close();
    if(host.matches(":popover-open"))host.hidePopover();
    host.remove();
  }
  function visible(video){
    const rect=video.getBoundingClientRect();
    const left=Math.max(rect.left,0),right=Math.min(rect.right,innerWidth);
    const top=Math.max(rect.top,0),bottom=Math.min(rect.bottom,innerHeight);
    if(right-left<176||bottom-top<90||!video.checkVisibility({opacityProperty:true,visibilityProperty:true}))return null;
    return {right,top,width:right-left,height:bottom-top};
  }
  function valid(session){
    return current===session && session.video.isConnected && visible(session.video) &&
      session.identity.key===playerIdentity(session.video).key;
  }
  function track(){
    if(!current)return;
    const {video,identity}=current;
    const rect=visible(video);
    if(!rect||!video.isConnected)return hide();
    if(playerIdentity(video).key!==identity.key){
      hide();
      if(pointer&&at(...pointer)===video)show(video);
      return;
    }
    if(pointer&&at(...pointer)!==video)return hide();
    host.style.setProperty("right",(innerWidth-rect.right+12)+"px","important");
    host.style.setProperty("top",(rect.top+12)+"px","important");
    host.style.setProperty("max-width",(rect.width-24)+"px","important");
    panel.style.maxHeight=Math.max(45,rect.height-62)+"px";
    panel.classList.toggle("narrow",rect.width<255);
    frame=requestAnimationFrame(track);
  }
  function show(video){
    hide();
    if(!video||!visible(video))return;
    const identity=playerIdentity(video);
    current={video,identity,inspected:new Map()};
    label.textContent="Download";
    trigger.disabled=false;
    trigger.title=videoTitle(video)||(identity.sources.length?displayFile(identity.sources[0].url):"Download video");
    document.documentElement.append(host);
    host.showPopover?.();
    track();
  }
  async function choose(session,item,event){
    if(!event.isTrusted||session.busy||!valid(session))return;
    if(!session.identity.sources.length && session.matchedDuration!==session.video.duration)return hide();
    if(event.detail&&at(event.clientX,event.clientY)!==session.video)return hide();
    session.busy=true;
    close();
    trigger.disabled=true;
    label.textContent="Opening…";
    const title=videoTitle(session.video);
    const quality=qualityName(item);
    const request=item.kind==="direct"?
      {type:"download",url:item.url,quality}:{type:"streams",items:[[item.url,item.kind,item.id,quality]]};
    let ok=false;
    try{ok=await chrome.runtime.sendMessage({...request,title,audio:!!item.audio})}catch{}
    if(current!==session)return;
    label.textContent=ok?"Opened":"Try again";
    setTimeout(()=>{
      if(current!==session)return;
      session.busy=false;
      trigger.disabled=false;
      label.textContent="Download";
    },1400);
  }
  function drawRow(session,item,highlight){
    const row=document.createElement("button");
    row.className=highlight?"row current":"row";
    row.innerHTML='<span class="name"></span><span class="size"></span><span class="format"></span>';
    const name=row.querySelector(".name"),size=row.querySelector(".size");
    const quality=qualityName(item);
    name.textContent=quality;
    if(!item.audio && item.height>=2160){
      name.textContent=item.height>=4320?"8K":"4K";
      const detail=document.createElement("small");
      detail.textContent=item.height+"p";
      name.append(detail);
    }
    row.querySelector(".format").textContent=item.format;
    size.textContent=sizeLabel(item);
    const file=displayFile(item.url);
    row.title=[videoTitle(session.video),file,item.audio?"Requires an audio track":"",item.rate?"Estimated size":""].filter(Boolean).join("\n");
    row.setAttribute("aria-label",quality+" · "+item.format+" · "+file);
    row.onclick=event=>choose(session,item,event);
    if(item.audio){
      const group=document.createElement("div");
      group.className="audio";
      row.insertAdjacentHTML("afterbegin",'<svg viewBox="0 0 24 24"><path d="M9 17V5l10-2v12M9 9l10-2"/><ellipse cx="6" cy="17" rx="3" ry="2.5"/><ellipse cx="16" cy="15" rx="3" ry="2.5"/></svg>');
      group.append(row);
      rows.append(group);
    }else{
      rows.append(row);
      if(item.kind==="direct"){
        chrome.runtime.sendMessage({type:"length",url:item.url}).then(bytes=>{
          if(bytes&&row.isConnected)size.textContent=sizeLabel({bytes});
        }).catch(()=>{});
      }
    }
  }
  async function open(session){
    panel.hidden=false;
    trigger.setAttribute("aria-expanded","true");
    heading.title=videoTitle(session.video);
    rows.innerHTML="<p>Reading qualities\u2026</p>";
    const token=session.token={};
    const read=inspect.bind(null,session.inspected);
    let identity=session.identity,items=[];
    try{
      if(!identity.sources.length)identity=await matchStream(session.video,identity,read);
      if(!identity?.sources.length){
        if(session.token===token&&!panel.hidden&&valid(session))
          rows.innerHTML="<p>No download source could be matched to this video.</p>";
        return;
      }
      session.matchedDuration=session.video.duration;
      items=await qualityChoices(session.video,identity,read);
    }catch{}
    if(session.token!==token||panel.hidden||!valid(session))return;
    rows.replaceChildren();
    if(!items.length){rows.innerHTML="<p>No supported tracks found.</p>";return}
    const height=session.video.videoHeight;
    const highlight=items.find(row=>!row.audio&&height&&row.height===height);
    for(const item of items)drawRow(session,item,item===highlight);
  }
  document.addEventListener("loadedmetadata",event=>{
    if(current?.video===event.target&&!panel.hidden&&!current.identity.sources.length)open(current);
  },true);
  trigger.onclick=event=>{
    if(!event.isTrusted||!current||!valid(current))return hide();
    if(panel.hidden)open(current);
    else close();
  };
  root.addEventListener("keydown",event=>{
    if(event.key==="Escape"){close();trigger.focus();return}
    if(!["ArrowDown","ArrowUp"].includes(event.key))return;
    event.preventDefault();
    const buttons=[trigger,...rows.querySelectorAll("button")];
    const index=buttons.indexOf(root.activeElement);
    buttons[(index+(event.key==="ArrowDown"?1:-1)+buttons.length)%buttons.length].focus();
  });
  // Intercept only our own controls before document-wide ad listeners.
  // The closed shadow root retargets events to the host outside the tree.
  for(const type of ["pointerdown","pointerup","mousedown","mouseup","click","dblclick","auxclick"]){
    window.addEventListener(type,event=>{
      if(event.target!==host)return;
      event.stopImmediatePropagation();
      if(type!=="click"||!event.isTrusted)return;
      const target=event.detail?root.elementFromPoint(event.clientX,event.clientY):root.activeElement;
      const button=target?.closest("button");
      if(button&&!button.disabled)button.onclick?.(event);
    },true);
  }
  document.addEventListener("pointermove",event=>{
    pointer=[event.clientX,event.clientY];
    if(event.target===host)return;
    const video=at(...pointer);
    if(current?.video!==video)show(video);
  },true);
  document.addEventListener("pointerdown",event=>{
    if(current&&event.target!==host)close();
  },true);
  document.addEventListener("mouseleave",hide);
  document.addEventListener("fullscreenchange",hide);
  document.addEventListener("emptied",event=>{if(event.target===current?.video)close()},true);
})();
