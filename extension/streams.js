// Record manifest URLs for this document only. A request alone never binds
// a playlist to the hovered player, even when only one video is visible.
const playlists=new Map();
chrome.runtime.onMessage.addListener(message=>{
  if(message.type!=="playlist")return;
  playlists.delete(message.url);
  playlists.set(message.url,message.kind);
  if(playlists.size>64)playlists.delete(playlists.keys().next().value);
});

async function matchStream(video,identity,inspect){
  const duration=video.duration;
  if(!identity.src.startsWith("blob:")||video.mediaKeys||video.srcObject||
     !Number.isFinite(duration)||duration<=0)return null;
  const sameLength=n=>Number.isFinite(n)&&Math.abs(n-duration)<0.35;
  // Similar clips in a feed cannot be distinguished by duration.
  for(const other of document.querySelectorAll("video")){
    if(other!==video&&sameLength(other.duration))return null;
  }
  const sources=new Map(playlists);
  for(const entry of performance.getEntriesByType("resource")){
    const kind=manifestType(entry.name);
    if(kind&&/^https?:/.test(entry.name))sources.set(entry.name,kind);
  }
  const recent=[...sources].slice(-12);
  const data=await Promise.all(recent.map(async ([url,kind])=>({
    url,kind,info:await inspect(url,kind)
  })));
  const candidates=new Map(),children=new Set();
  const media=new Map(data.filter(p=>p.info?.duration).map(p=>[p.url,p.info.duration]));
  for(const {url,kind,info} of data){
    if(!info)continue;
    const source={url,kind};
    if(kind==="DASH"){
      const tracks=dashChoices(info,{duration:NaN});
      if(tracks.some(t=>!t.audio&&sameLength(t.duration)))candidates.set(url,source);
    }else if(info.duration){
      if(sameLength(info.duration))candidates.set(url,source);
    }else if(info.text.includes("#EXT-X-STREAM-INF:")){
      const tracks=hlsChoices(info,source);
      for(const track of tracks)children.add(track.url);
      if(tracks.some(t=>!t.audio&&sameLength(media.get(t.url))))candidates.set(url,source);
    }
  }
  for(const child of children)candidates.delete(child);
  if(candidates.size!==1||video.duration!==duration)return null;
  return {...identity,sources:[...candidates.values()]};
}
