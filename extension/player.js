// Only allow URLs declared by this player. A frame can preload many unrelated
// manifests, so network activity alone never establishes ownership.
function playerIdentity(video) {
  const children=[...video.querySelectorAll("source[src]")];
  const urls=children.map(el=>el.src);
  const src=video.currentSrc || video.src || urls[0] || "";
  const hints=[video.dataset.src,video.dataset.hls,video.dataset.manifest,
    video.dataset.manifestUrl,video.dataset.dash,video.dataset.videoSrc];
  const wrapper=video.closest("[data-hls],[data-manifest-url],[data-video-src],[data-dash]");
  if(wrapper && wrapper!==video && wrapper.querySelectorAll("video").length===1){
    hints.push(wrapper.dataset.hls,wrapper.dataset.manifestUrl,wrapper.dataset.videoSrc,wrapper.dataset.dash);
  }
  const key=JSON.stringify([src,video.src,urls,hints,video.poster,!!video.mediaKeys,!!video.srcObject]);
  const sources=new Map();
  function add(value,type,label){
    if(!value)return;
    try{
      const url=new URL(value,video.baseURI);
      if(!/^https?:$/.test(url.protocol))return;
      const kind=manifestType(url.href,type)||"direct";
      if(kind==="direct"&&!directVideoUrl(url.href))return;
      sources.set(url.href,{url:url.href,kind,label,type});
    }catch{}
  }
  if(!video.srcObject&&!video.mediaKeys){
    add(src);
    // A src attribute overrides nested source elements in HTML.
    if(!video.src || video.src.startsWith("blob:")){
      for(const el of children){
        add(el.src,el.type,el.getAttribute("label")||el.dataset.quality||el.getAttribute("res")||
          el.getAttribute("size")||el.dataset.resolution);
      }
    }
    if(!sources.size){
      for(const value of hints){
        if(value && (manifestType(value)||/\.(mp4|webm|mov|m4v|ogv)([?#]|$)/i.test(value)))add(value);
      }
    }
  }
  return {key,src,sources:[...sources.values()]};
}

function displayFile(url) {
  const path=new URL(url);
  const name=path.pathname.split("/").pop()||path.host;
  try{return decodeURIComponent(name).replace(/[\u0000-\u001f\u202a-\u202e\u2066-\u2069]/g,"")}
  catch{return name}
}
