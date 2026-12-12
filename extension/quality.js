function resolution(value){
  const text=String(value||"");
  const size=text.match(/\d{2,5}x(\d{2,5})/i);
  return Number(size?.[1]||text.match(/\b(\d{3,4})p?\b/i)?.[1])||0;
}

function videoChoice(source,video){
  const current=source.url===video.currentSrc;
  const height=resolution(source.label)||(current&&video.videoHeight)||resolution(displayFile(source.url).match(/(?:^|\D)(\d{3,4}p)(?!\d)/i)?.[1]);
  const format=source.kind==="direct"?
    (source.type?.split(";")[0].split("/")[1]||new URL(source.url).pathname.match(/\.(mp4|webm|mov|m4v|ogv)$/i)?.[1]||"Video").toUpperCase():"MP4";
  return {...source,height,format,duration:video.duration};
}

function hlsChoices(data,base){
  const lines=data.text.split(/\r?\n/).map(line=>line.trim()).filter(Boolean);
  const choices=[];
  let audio;
  for(const [i,line] of lines.entries()){
    if(line.startsWith("#EXT-X-MEDIA:")&&/TYPE=AUDIO/.test(line)){
      const path=/URI="([^"]+)"/.exec(line)?.[1];
      if(path&&(!audio||line.includes("DEFAULT=YES")))audio=new URL(path,data.base).href;
    }
    if(!line.startsWith("#EXT-X-STREAM-INF:")||!lines[i+1]||lines[i+1].startsWith("#"))continue;
    const url=new URL(lines[i+1],data.base);
    if(!/^https?:$/.test(url.protocol))continue;
    const height=resolution(/RESOLUTION=(\d+x\d+)/i.exec(line)?.[1]);
    const rate=Number(/AVERAGE-BANDWIDTH=(\d+)/.exec(line)?.[1]||/[:,]\s*BANDWIDTH=(\d+)/.exec(line)?.[1]);
    choices.push({...base,url:url.href,height,rate});
  }
  if(!choices.length)choices.push({...base,duration:data.duration||base.duration});
  if(audio&&/^https?:\/\//i.test(audio))choices.push({...base,url:audio,audio:true});
  return choices;
}

function dashChoices(data,base){
  const doc=new DOMParser().parseFromString(data.text,"application/xml");
  if(doc.querySelector("ContentProtection, parsererror"))return [];
  const t=/^PT(?:(\d+)H)?(?:(\d+)M)?(?:([\d.]+)S)?$/.exec(doc.documentElement.getAttribute("mediaPresentationDuration"));
  const duration=t?Number(t[1]||0)*3600+Number(t[2]||0)*60+Number(t[3]||0):base.duration;
  const choices=[];
  for(const rep of doc.querySelectorAll("Representation[id]")){
    const attr=key=>rep.getAttribute(key)||rep.parentElement.getAttribute(key);
    const mime=attr("mimeType");
    if(!["video/mp4","audio/mp4"].includes(mime))continue;
    choices.push({...base,id:rep.getAttribute("id"),audio:mime==="audio/mp4",
      height:Number(attr("height")),rate:Number(attr("bandwidth")),duration});
  }
  return choices;
}

function qualityName(item){
  if(item.audio)return "Audio only";
  if(item.height>=2160)return (item.height>=4320?"8K ":"4K ")+item.height+"p";
  if(item.height)return item.height+"p"+(item.height===1080?" HD":"");
  if(item.rate)return (item.rate/1000000).toFixed(1)+" Mbps";
  return item.label || (item.kind==="direct"?"Original":"Auto");
}

function sizeLabel(item){
  const bytes=item.bytes||item.duration*item.rate/8;
  if(!Number.isFinite(bytes)||bytes<=0)return "—";
  const unit=bytes>=1e9?"GB":bytes>=1e6?"MB":"KB";
  const count=bytes/({GB:1e9,MB:1e6,KB:1e3}[unit]);
  return (item.bytes?"":"≈ ")+Number(count.toFixed(count<10?2:1))+" "+unit;
}

async function qualityChoices(video,identity,inspect){
  const groups=await Promise.all(identity.sources.map(async source=>{
    const base=videoChoice(source,video);
    if(source.kind==="direct")return [base];
    const data=await inspect(source.url,source.kind);
    if(!data)return [base];
    if(source.kind==="DASH")return dashChoices(data,base);
    const variants=hlsChoices(data,base);
    if(variants[0]?.rate && !Number.isFinite(base.duration)){
      const media=await inspect(variants[0].url,"HLS");
      if(media?.duration)for(const item of variants)item.duration=media.duration;
    }
    return variants;
  }));
  const rows=groups.flat().sort((a,b)=>(b.height||0)-(a.height||0)||(b.rate||0)-(a.rate||0));
  const unique=new Map();
  for(const row of rows)unique.set(JSON.stringify([row.url,row.id,row.audio]),row);
  const videos=[...unique.values()].filter(row=>!row.audio);
  // Prefer a dedicated audio track. Otherwise extract from the smallest
  // muxed variant. DASH video representations have no embedded audio.
  const audio=rows.find(row=>row.audio)||videos.findLast(row=>row.kind!=="DASH");
  if(audio)videos.push({...audio,audio:true,format:"MP3",rate:192000,bytes:0});
  return videos;
}
