function directVideoUrl(value) {
  try {
    const url = new URL(value);
    if (!["http:", "https:"].includes(url.protocol)) return null;
    if (/\.(m3u8?|mpd|m4s|ism|ts)$/i.test(url.pathname)) return null;
    return url.href;
  } catch {
    return null;
  }
}

function manifestType(url, mime = "") {
  if (/mpegurl/i.test(mime) || /\.m3u8?([?#]|$)/i.test(url)) return "HLS";
  if (/dash\+xml/i.test(mime) || /\.mpd([?#]|$)/i.test(url)) return "DASH";
}
