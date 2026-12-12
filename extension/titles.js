// Stay inside the current card on feeds. Page metadata is only a fallback
// for a player on a page with no other videos.
function usefulTitle(...values) {
  for (const value of values) {
    if (typeof value !== "string") continue;
    const text=value.replace(/\s+/g," ").trim();
    if (!text || /^(?:play|pause|watch|download|video|player|video player|play video|watch video|untitled|home|feed)$/i.test(text)) continue;
    if (/^(?:https?:|blob:|data:|directory listing for )/i.test(text)) continue;
    return text.slice(0,300);
  }
  return "";
}

function elementTitle(el) {
  const ids=el.getAttribute("aria-labelledby")?.trim().split(/\s+/) || [];
  const label=ids.map(id=>el.getRootNode().getElementById(id)?.textContent).join(" ");
  return usefulTitle(el.dataset.videoTitle,el.dataset.title,el.title,label,el.getAttribute("aria-label"));
}

function videoTitle(video) {
  const own=elementTitle(video);
  if (own) return own;
  const selectors=["[data-video-title]", "[itemprop='name']", "figcaption",
    ".video-title, .videoTitle, [data-testid='video-title']", "h1,h2,h3,[role='heading']"];
  let card=video.parentElement;
  for (let level=0; card && card!==document.body && level<8; level++,card=card.parentElement) {
    if (card.querySelectorAll("video").length!==1) break;
    const title=usefulTitle(card.dataset.videoTitle,card.dataset.title);
    if (title) return title;
    for (const selector of selectors) {
      const nodes=card.querySelectorAll(selector);
      if (nodes.length!==1) continue;
      const el=nodes[0];
      const text=usefulTitle(el.dataset.videoTitle,el.getAttribute("content"),el.textContent);
      if (text) return text;
    }
    if (card.matches("article,figure,li,[role=article],[role=listitem]")) break;
  }
  if (document.querySelectorAll("video").length!==1 || video.closest('[role="feed"]')) return "";
  return usefulTitle(
    document.querySelector('meta[property="og:title"]')?.content,
    document.querySelector('meta[name="twitter:title"]')?.content,
    document.querySelector("h1")?.textContent,
    document.title
  );
}

// Remember the specific target of the native menu, including duplicate URLs.
let menuTarget;
document.addEventListener("contextmenu",event=>{
  menuTarget=null;
  if (!event.isTrusted) return;
  const path=event.composedPath();
  const video=path.find(el=>el instanceof HTMLVideoElement);
  const link=path.find(el=>el instanceof HTMLAnchorElement);
  if (video) menuTarget={url:video.currentSrc||video.src,title:videoTitle(video)};
  else if (link && /\.(?:mp4|webm|mov|m4v|mkv|avi|m3u8?|mpd)$/i.test(link.pathname)) {
    menuTarget={url:link.href,title:elementTitle(link)||usefulTitle(link.textContent)};
  }
},true);

chrome.runtime.onMessage.addListener((message,sender,reply)=>{
  if (message.type!=="menuTitle") return;
  reply(menuTarget?.url===message.url?menuTarget.title:"");
});
