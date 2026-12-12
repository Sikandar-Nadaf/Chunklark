const $ = selector => document.querySelector(selector);
const paths = {
  download:"M12 3v12m-5-5 5 5 5-5M4 15v5h16v-5",
  plus:"M5 12h14M12 5v14", close:"M6 6l12 12M6 18 18 6",
  pause:"M8 5v14M16 5v14", play:"M6 4v16l13-8Z",
  audio:"M9 17V5l10-2v12M9 9l10-2M9 17a3 3 0 1 1-6 0 3 3 0 1 1 6 0M19 15a3 3 0 1 1-6 0 3 3 0 1 1 6 0",
  file:"M5 2h9l5 5v15H5zM14 2v6h5M9 13h6M9 17h5",
  film:"M3 5h18v14H3zM9 9v6l6-3Z",
  folder:"M3 18V5h7l2 3h9v3M3 19l3-8h16l-3 8Z",
  refresh:"M20 10a8 8 0 1 0-1 7M20 4v6h-6",
  error:"M12 8v5m0 3v.1M3 12a9 9 0 1 0 18 0 9 9 0 1 0-18 0"
};
function fileIcon(name){
  if(/\.mp3$/i.test(name))return "audio";
  return /\.(mp4|webm|mov|mkv|avi)$/i.test(name)?"film":"file";
}
function icon(name){
  return '<svg aria-hidden="true" width="17" height="17" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="'+paths[name]+'"/></svg>';
}
document.querySelectorAll("[data-icon]").forEach(el=>el.innerHTML=icon(el.dataset.icon));
const dialog=$("dialog"), form=$("form"), url=$("#url"), format=$("#format"), filename=$("#name");
let jobs=[], filter="All", folder="", toastTimer, sequence=0;
function warn(message){
  const el=$("#toast");
  (dialog.open?dialog:document.body).append(el);
  el.textContent=message;
  el.hidden=false;
  clearTimeout(toastTimer);
  toastTimer=setTimeout(()=>el.hidden=true,4500);
}
async function api(action,fields={}){
  const response=await fetch("/api",{method:"POST",headers:{"Content-Type":"application/json"},body:JSON.stringify({action,...fields})});
  const data=await response.json();
  if(data.error)throw Error(data.error);
  return data;
}
async function update(action="list",fields={}){
  const version=++sequence;
  try{
    const data=await api(action,fields);
    if(version===sequence && data.jobs){
      folder=data.root;
      $("#connection").className="";
      $("#connection").textContent="Connected to local engine";
      if(JSON.stringify(jobs)!==JSON.stringify(data.jobs)||!$("nav button")){
        if(!$("nav button")){jobs=data.jobs;render()}
        else paintChanges(data.jobs);
      }
    }
    return true;
  }catch(error){
    if(action==="list"){
      $("#connection").className="off";
      $("#connection").textContent="Engine offline \u00b7 reconnecting";
    }else warn(error.message);
    return false;
  }
}
function size(n){
  if(n<1024)return n+" B";
  const unit=Math.min(3,Math.floor(Math.log(n)/Math.log(1024)));
  return (n/1024**unit).toFixed(1)+" "+["B","KB","MB","GB"][unit];
}
function describe(j){
  if(j.state==="Done"){
    const summary=[];
    if(j.missing)summary.push(j.missing+" unavailable");
    if(j.skipped>j.missing||(!j.missing&&j.skipped))summary.push((j.skipped-(j.missing||0))+" PNG placeholders");
    if(j.skipped)summary.push("Possible playback gaps");
    return [...summary,size(j.done),j.folder].join(" \u00b7 ");
  }
  if(j.state==="Failed")return j.message;
  if(j.state==="Queued")return "Saved for later \u00b7 "+j.folder;
  if(!j.total && !j.done)return j.message||j.state;
  const pieces=[j.direct?size(j.done)+(j.total?" of "+size(j.total):""):j.done+" of "+j.total+" parts"];
  if(j.message && j.message!=="Downloading")pieces.push(j.message);
  else if(j.speed>0){
    pieces.push((j.direct?size(j.speed):j.speed.toFixed(1)+" parts")+"/s");
    const seconds=Math.ceil((j.total-j.done)/j.speed);
    if(seconds>0)pieces.push(seconds>60?Math.ceil(seconds/60)+" min left":seconds+" sec left");
  }
  const active=j.lanes?.reduce((sum,lane)=>sum+lane.active,0);
  if(active)pieces.push(active+" active");
  return pieces.join(" \u00b7 ");
}
function paintProgress(card,j){
  const track=card.querySelector(".track");
  const lanes=j.lanes?.length?j.lanes:[{done:j.done,total:j.total,partial:0}];
  if(track.childElementCount!==lanes.length)track.replaceChildren();
  lanes.forEach((lane,index)=>{
    const bar=track.children[index]||document.createElement("progress");
    bar.max=lane.total||1;
    if(lane.total)bar.value=lane.done+lane.partial;
    bar.classList.toggle("working",!!lane.active);
    bar.classList.toggle("retry",!!lane.failed);
    const label=j.direct?(lanes.length>1?"Part "+(index+1)+" of "+lanes.length+" - "+size(lane.done)+" of "+size(lane.total):"Download progress"):
      "Section "+(index+1)+" \u00b7 "+lane.done+" of "+lane.total+" parts"+
      (lane.active?" \u00b7 "+lane.active+" active":"")+
      (lane.failed?" \u00b7 "+lane.failed+" waiting to retry":"");
    bar.title=label;
    bar.setAttribute("aria-label",label);
    if(!bar.parentNode)track.append(bar);
  });
  const percent=card.querySelector(".percent");
  const partial=lanes.reduce((sum,l)=>sum+l.partial,0);
  percent.hidden=!j.total;
  if(j.total)percent.textContent=Math.floor((j.done+partial)*100/j.total)+"%";
}

// Keep progress nodes and buttons in place while requests are in flight.
function paintChanges(next){
  if(next.length!==jobs.length||next.some((j,i)=>j.id!==jobs[i].id||j.state!==jobs[i].state)){
    jobs=next;
    render();
    return;
  }
  jobs=next;
  const byId=new Map(jobs.map(j=>[j.id,j]));
  for(const card of document.querySelectorAll("#list article")){
    const job=byId.get(card.dataset.id);
    card.querySelector("small").textContent=describe(job);
    if(card.querySelector(".track"))paintProgress(card,job);
  }
}

function render(){
  const done=jobs.filter(j=>j.state==="Done");
  const active=jobs.filter(j=>["Downloading","Pausing","Paused","Queued"].includes(j.state));
  const groups={"All":jobs,"In progress":active,"Done":done};
  $("#counts").textContent=active.length+" in progress \u00b7 "+done.length+" done";
  $("#clear").disabled=!done.length;
  $("nav").replaceChildren();
  for(const [name,rows] of Object.entries(groups)){
    const btn=document.createElement("button");
    btn.textContent=name+" ("+rows.length+")";
    btn.className=filter===name?"on":"";
    btn.setAttribute("aria-pressed",String(filter===name));
    btn.onclick=()=>{filter=name;render()};
    $("nav").append(btn);
  }
  const list=$("#list");
  list.replaceChildren();
  if(!groups[filter].length){
    list.innerHTML='<div class="empty"><svg width="134" height="98" viewBox="0 0 134 98" fill="none" stroke="#127448" stroke-width="1.8" stroke-linejoin="round"><ellipse cx="65" cy="87" rx="48" ry="5" fill="#e9f7ed" stroke="none"/><path d="M27 74V33Q27 28 32 28H51L59 35H99Q105 35 105 41V74Z" fill="#99d7ad"/><rect x="47" y="10" width="44" height="53" rx="5" fill="#fafffb" transform="rotate(8 69 36)"/><path d="M69 22v18m-7-7 7 7 7-7" stroke-width="3" stroke-linecap="round"/><path d="M27 81 20 53Q19 48 25 48H55L62 54H109Q114 54 112 60L106 81Q105 85 100 85H33Q28 85 27 81Z" fill="#d2f4db"/><path d="M56 67H78M112 21v10m-5-5h10M15 34v6m-3-3h6" stroke-linecap="round"/></svg><h2></h2><p></p></div>';
    $(".empty h2").textContent=filter==="All"?"No downloads yet":filter==="Done"?"No completed downloads":"No downloads in progress";
    $(".empty p").textContent=filter==="Done"?"Finished files will appear here.":"Add a file link or use the browser extension to get started.";
  }
  for(const j of groups[filter]){
    const card=document.createElement("article");
    card.dataset.id=j.id;
    card.className=j.state;
    card.innerHTML='<div class="row"><i>'+icon(j.state==="Failed"?"error":fileIcon(j.name))+'</i><div class="info"><div class="title"><b></b><span class="badge"></span></div><small></small></div><div class="controls"></div></div>';
    card.querySelector("b").textContent=j.name;
    card.querySelector("b").title=j.name;
    const partial=j.state==="Done"&&j.skipped>0;
    card.classList.toggle("partial",partial);
    card.querySelector(".badge").textContent=partial?"Partial":j.state;
    card.querySelector("small").textContent=describe(j);
    const controls=card.querySelector(".controls");
    function action(type,title,symbol){
      const button=document.createElement("button");
      button.title=title;
      button.setAttribute("aria-label",title+" "+j.name);
      button.innerHTML=icon(symbol);
      button.onclick=()=>update(type,{id:j.id});
      controls.append(button);
    }
    if((active.includes(j)&&j.state!=="Queued")||(j.state==="Failed"&&j.total)){
      const track=document.createElement("div");
      track.className="track";
      card.append(track);
      controls.innerHTML='<span class="percent"></span>';
      paintProgress(card,j);
    }
    if(j.state==="Downloading")action("pause","Pause","pause");
    if(j.state==="Done")action("folder","Open folder","folder");
    if(["Failed","Paused","Queued"].includes(j.state)){
      if(j.state==="Failed")action("resume","Retry","refresh");
      else action("resume",j.state==="Queued"?"Start":"Resume","play");
      action("remove","Remove from list","close");
    }
    list.append(card);
  }
}
let selection, ticket, autoName;
function preview(reset,chosenFormat=selection?.[1]){
  let parsed;
  try{parsed=new URL(url.value)}catch{}
  if(reset){
    const path=parsed?.pathname||"";
    format.value=/\.mpd$/i.test(path)?"DASH":/\.m3u8?$/i.test(path)?"HLS":"direct";
    if(chosenFormat)format.value=chosenFormat;
    let base=path.split("/").pop()||"download";
    try{base=decodeURIComponent(base)}catch{}
    base=base.replace(/[\\/:*?"<>|\x00-\x1f]/g,"_").replace(/[. ]+$/,"")||"download";
    if(format.value!=="direct")base=base.replace(/\.[^.]+$/,"")+".mp4";
    const suggested=selection?.[1]===format.value && selection[4];
    filename.value=suggested || (base.length>240?base.slice(-240):base);
    autoName=!suggested;
  }
  $(".preview i").innerHTML=icon(fileIcon(filename.value));
  $("#preview").textContent=filename.value||"File";
  $("#host").textContent=parsed?.host||"Direct file or playlist";
  $("#note").textContent=format.value==="direct"?(autoName?"The server may suggest a filename. Edit it here to keep your own.":"The file will be saved with this name."):format.value==="DASH"?"Static DASH \u00b7 video only":"Highest bandwidth variant \u00b7 embedded audio only";
  if(selection?.[5]){
    $("#note").textContent="Audio only \u00b7 MP3 at 192 kbps. Requires an audio track.";
  }else if(selection?.[3]&&selection[1]===format.value){
    $("#note").textContent=selection[3]+(format.value==="DASH"?" - video only":format.value==="HLS"?" - embedded audio only":"");
  }
}
async function setFolder(path){
  $("#folder").value=path;
  $("#folder").title=path;
  $("#space").textContent="";
  try{
    const {free}=await api("space",{folder:path});
    if(free!=null && $("#folder").value===path)$("#space").textContent=size(free)+" available";
  }catch(error){warn(error.message)}
}
function openDialog(items=[],key=null){
  ticket=key;
  form.reset();
  setFolder(folder);
  const sources=$("#sources select");
  sources.replaceChildren();
  for(const [link,kind] of items){
    const parsed=new URL(link);
    sources.add(new Option(kind+" \u00b7 "+parsed.host+parsed.pathname,link));
  }
  $("#sources").hidden=items.length<2;
  sources.onchange=()=>{
    selection=items[sources.selectedIndex];
    format.disabled=!!selection?.[5];
    url.value=sources.value;
    preview(true);

  };
  sources.onchange();
  dialog.showModal();
  (items.length?filename:url).focus();
}
url.oninput=()=>{format.disabled=false;ticket=null;selection=null;preview(true)};
filename.oninput=()=>{autoName=false;preview(false)};
format.onchange=()=>preview(autoName,format.value);
$("#new").onclick=()=>openDialog();
$("#close").onclick=$("#cancel").onclick=()=>dialog.close();
$("#clear").onclick=()=>{if(filter==="Done")filter="All";update("clear")};
$("#refresh").onclick=()=>update();
$("#browse").onclick=async()=>{
  $("#browse").disabled=true;
  try{const result=await api("browse");if(result.folder)setFolder(result.folder)}
  catch(error){warn(error.message)}
  finally{$("#browse").disabled=false}
};
form.onsubmit=async event=>{
  event.preventDefault();
  if(form.dataset.busy)return;
  form.dataset.busy="true";
  const fields={audio:!!selection?.[5],autoName,ticket,representation:format.value==="DASH"?selection?.[2]:null,name:filename.value,url:url.value,folder:$("#folder").value,direct:format.value==="direct"};
  if(await update(event.submitter?.value||"add",fields)){filter="All";dialog.close();render()}
  delete form.dataset.busy;
};
(async()=>{
  await update();
  const fragment=location.hash.slice(1);
  history.replaceState(null,"","/");
  if(fragment){
    try{
      if(fragment.startsWith("session=")){
        const key=fragment.slice(8);
        openDialog(await api("choices",{ticket:key}),key);
      }else openDialog(JSON.parse(decodeURIComponent(fragment)));
    }
    catch{warn("Cannot read this video link.")}
  }
  async function poll(){
    await update();
    schedule();
  }
  function schedule(){
    const busy=jobs.some(j=>j.state==="Downloading"||j.state==="Pausing");
    setTimeout(poll,busy&&!document.hidden?350:1400);
  }
  schedule();
})();
