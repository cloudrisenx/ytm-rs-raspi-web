"use strict";

const $ = (id) => document.getElementById(id);
const PLAY = "M8 5v14l11-7z";
const PAUSE = "M6 5h4v14H6zm8 0h4v14h-4z";
// Both as two four-cornered halves, so one can turn into the other corner by corner.
const HALVES = { [PLAY]: "M8 5L13.5 8.5L13.5 15.5L8 19ZM13.5 8.5L19 12L19 12L13.5 15.5Z", [PAUSE]: "M6 5L10 5L10 19L6 19ZM14 5L18 5L18 19L14 19Z" };
const corners = (d) => ({ d: 'path("' + HALVES[d] + '")' });
const HISTORY = "M2.8 2Q2.3 2.2 2.1 2.6L2 2.7V8.3L2.1 8.4Q2.3 8.8 2.6 8.9L2.8 9L7.6 9Q8.1 9 8.3 9Q8.5 8.9 8.6 8.8L8.6 8.8Q8.9 8.6 9 8.3Q9.1 7.9 8.9 7.6Q8.8 7.3 8.5 7.1Q8.4 7 8 7Q7.7 7 6.7 7H5.5L5.9 6.6Q7.1 5.4 8.6 4.7Q10.2 4 12.1 4Q13.7 4 15.1 4.6Q17.1 5.4 18.4 7.2Q19.7 8.9 20 11Q20 11.4 20 12Q20 12.6 20 13Q19.7 15.1 18.4 16.9Q17 18.6 15 19.4Q13.6 20 12 20Q11.6 20 11.2 20Q10.9 19.9 10.4 19.8Q8.9 19.5 7.6 18.7Q6.3 17.8 5.4 16.5Q4.5 15.2 4.2 13.7Q4.1 12.9 4.1 12.4Q4 11.8 3.9 11.6Q3.8 11.3 3.5 11.1Q3.4 11.1 3.3 11Q3.2 11 3 11Q2.8 11 2.8 11Q2.7 11.1 2.6 11.1Q2.3 11.3 2.1 11.6Q2 11.8 2.1 12.7Q2.1 13.5 2.3 14.4Q2.8 16.4 4.1 18.1Q5.4 19.7 7.2 20.7Q9 21.8 11.1 22Q11.4 22 12 22Q12.6 22 12.9 22Q15.3 21.7 17.3 20.5Q19.3 19.2 20.5 17.3Q21.8 15.3 22 12.9Q22 12.6 22 12Q22 11.4 22 11.1Q21.8 8.5 20.3 6.3Q18.8 4.2 16.4 3Q15.4 2.5 14.4 2.3Q13.4 2 12.3 2Q10.4 2 8.7 2.5Q7.5 3 6.5 3.6Q5.5 4.2 4.5 5.1L4 5.6V2.7L3.9 2.6Q3.8 2.3 3.5 2.1Q3.3 2 3.1 2Q2.8 2 2.8 2ZM11.8 6Q11.6 6.1 11.4 6.3Q11.2 6.4 11.1 6.6L11 6.8V12.3L11.1 12.4Q11.2 12.6 11.3 12.7Q11.5 12.8 12 13.1L13.5 13.9Q15.6 14.9 15.8 15Q16.2 15.1 16.5 14.9Q16.9 14.6 17 14.2Q17.1 13.9 16.9 13.6Q16.9 13.4 16.7 13.3Q16.6 13.2 16.2 13L13 11.4L13 6.7L12.9 6.6Q12.9 6.4 12.7 6.3Q12.6 6.2 12.5 6.1Q12.3 6 12.1 6Q11.9 6 11.8 6Z";
const CROSS = "M5.7 5Q5.3 5.2 5.1 5.6Q5 5.7 5 6Q5 6.3 5.1 6.4Q5.1 6.6 7.9 9.3L10.6 12L7.9 14.7Q5.1 17.4 5.1 17.6Q5 17.7 5 18Q5 18.2 5.1 18.4Q5.1 18.5 5.3 18.7Q5.5 18.9 5.6 18.9Q5.7 19 6 19Q6.3 19 6.4 18.9Q6.6 18.8 9.3 16.1L12 13.4L14.7 16.1Q17.4 18.8 17.6 18.9Q17.7 19 18 19Q18.2 19 18.4 18.9Q18.5 18.9 18.7 18.7Q18.8 18.5 18.9 18.4Q19 18.2 19 18Q19 17.7 18.9 17.6Q18.8 17.4 16.1 14.7L13.4 12L16.1 9.3Q18.8 6.6 18.9 6.4Q19 6.3 19 6Q19 5.7 18.9 5.6Q18.7 5.3 18.4 5.1Q18.3 5.1 18.2 5Q18.2 5 18 5Q17.8 5 17.7 5Q17.6 5.1 17.5 5.1Q17.4 5.2 14.7 7.9L12 10.6L7.1 5.8Q6.6 5.3 6.4 5.1Q6.3 5 6.1 5H6Q5.8 5 5.7 5Z";
const EASE_OUT = "cubic-bezier(.215, .61, .355, 1)"; // theme::ease_out
const MORE = "M12 4a2 2 0 1 1 0 4 2 2 0 0 1 0-4zm0 6a2 2 0 1 1 0 4 2 2 0 0 1 0-4zm0 6a2 2 0 1 1 0 4 2 2 0 0 1 0-4z";

let state = null;
let shownQueue = "";
let seeking = false;
let volumeBusy = false;
let signedIn = null;
let filter = "all";
let settings = {};
let tab = "home"; // where Back returns to from the first album or artist page
let pages = [];
let loads = 0;
let searches = 0;
let moodTitle = "";
let libTab = "playlists"; // the Library's tab
let downloading = null;
let shownJam = "";
let shownTransfer = "";
let lyrics = null; // {id, synced, lines} of the song whose lyrics were last asked for
const ratings = new Map();
const sending = new Set(); // ids whose rating is being sent
let ratingsTimer;
let wanted = null; // play/pause as just tapped, shown until the player agrees
let wantedTimer;
let shownError = "";
// Reduced motion, or the Pi drawing its own screen: nothing glides or fades by script.
const still = () => matchMedia("(prefers-reduced-motion: reduce)").matches || document.documentElement.classList.contains("kiosk");

async function api(path, body, signal) {
  const options = body === undefined ? { signal } : {
    method: "POST",
    headers: { "X-Requested-With": "aeri", "Content-Type": "application/json" },
    body: JSON.stringify(body),
  };
  const response = await fetch("/api/" + path, options).catch(() => {
    throw new Error("The player doesn't answer.");
  });
  if (response.status === 401) {
    location.href = "/login";
  }
  const data = await response.json().catch(() => ({}));
  if (!response.ok) {
    throw new Error(data.error || "The request failed.");
  }
  return data;
}

// Every status line: an open dialog covers the page's own.
// Messages fade after `ms`; 0 and progress ("…") stay until replaced.
let fading;
function say(text, ms = 4000) {
  clearTimeout(fading);
  if (text && ms && !text.endsWith("…")) fading = setTimeout(say, ms, "");
  for (const line of document.querySelectorAll('[role="status"]')) {
    if (line.id === "message") line.classList.toggle("on", Boolean(text));
    // The toast keeps its words while it fades out.
    if (line.textContent !== text && (text || line.id !== "message")) line.textContent = text;
  }
}

// Placeholder rows while a list loads.
const skeletons = () => Array.from({ length: 6 }, () => node("li", "skeleton"));
function skeletonList(kind) {
  const list = node("ul", kind);
  list.setAttribute("aria-busy", "true");
  list.setAttribute("aria-label", "Loading");
  list.append(...skeletons());
  return list;
}

// A question in the page's own dialog: resolves to the typed text (true without an
// input), or null when canceled, dismissed with Escape or tapped beside.
function ask(title, yes, value) {
  const dialog = $("ask");
  const input = $("ask-input");
  $("ask-title").textContent = title;
  $("ask-yes").textContent = yes;
  input.hidden = value === undefined;
  input.required = !input.hidden;
  input.value = value ?? "";
  dialog.returnValue = "";
  dialog.showModal();
  if (input.hidden) $("ask-no").focus();
  else input.select();
  return new Promise((resolve) => {
    dialog.addEventListener("close", () => resolve(dialog.returnValue !== "ok" ? null : input.hidden ? true : input.value.trim()), { once: true });
  });
}

function drawPlaying() {
  const playing = wanted ?? Boolean(state?.playing);
  document.body.classList.toggle("playing", playing);
  for (const button of document.querySelectorAll(".play-toggle")) {
    const glyph = button.querySelector("path");
    const next = playing ? PAUSE : PLAY;
    const from = glyph.getAttribute("d");
    if (from !== next) {
      glyph.setAttribute("d", next);
      // Safari has no `d` in CSS: there the new icon fades in.
      if (!still()) CSS.supports("d", corners(next).d) ? glyph.animate([corners(from), corners(next)], { duration: 117, easing: EASE_OUT }) : glyph.parentNode.animate([{ opacity: 0, scale: 0.7 }, {}], { duration: 117, easing: EASE_OUT });
    }
    button.setAttribute("aria-label", playing ? "Pause" : "Play");
  }
}

async function togglePlay() {
  if (!state?.track) return;
  wanted = !(wanted ?? state?.playing);
  drawPlaying();
  clearTimeout(wantedTimer);
  wantedTimer = setTimeout(() => {
    wanted = null;
    drawPlaying();
  }, 3000);
  if (!(await send(wanted ? "resume" : "pause", {}))) {
    wanted = null;
    drawPlaying();
  }
}

function clock(seconds) {
  const s = Math.floor(seconds || 0);
  return Math.floor(s / 60) + ":" + String(s % 60).padStart(2, "0");
}

function node(tag, className, text) {
  const el = document.createElement(tag);
  el.className = className;
  if (text !== undefined) el.textContent = text;
  return el;
}

function icon(path) {
  const ns = "http://www.w3.org/2000/svg";
  const svg = document.createElementNS(ns, "svg");
  svg.setAttribute("viewBox", "0 0 24 24");
  svg.setAttribute("aria-hidden", "true");
  const shape = document.createElementNS(ns, "path");
  shape.setAttribute("d", path);
  svg.append(shape);
  return svg;
}

// Everyone a song is by, for Hide artist; most songs only have the first.
const artistIds = (song) => song.artist_ids || (song.artist_id ? [song.artist_id] : []);
const songHidden = (id) => state?.hidden_songs?.some((song) => song.id === id);
// Songs put in the library or taken out here, since their list was answered.
const savedHere = new Map();
const hiddenBy = (ids) => state?.hidden_artists.find((a) => ids.some((id) => a.ids.includes(id)));

const cover = (id) => "/api/cover/" + encodeURIComponent(id);
// Sharp where it is drawn large.
const largeCover = (id) => cover(id) + "?size=large";

// One that didn't load leaves its plain box, as in the app, never the browser's broken picture. It
// is tried twice more, then again when the player or the page comes back.
const BLANK = "/blank.svg";
document.addEventListener("error", (event) => {
  const image = event.target;
  const src = image instanceof HTMLImageElement && image.getAttribute("src");
  if (!src || !/^\/api\/(local\/)?cover\//.test(src)) return;
  image.src = BLANK;
  const tries = image.dataset.failed === src ? Number(image.dataset.tries) + 1 : 1;
  Object.assign(image.dataset, { failed: src, tries });
  if (tries < 3) setTimeout(() => image.dataset.failed === src && retryCover(image), tries * tries * 3000);
}, true);
function retryCover(image) {
  if (image.isConnected && image.dataset.failed && image.getAttribute("src") === BLANK) image.src = image.dataset.failed;
}
function retryCovers() {
  for (const image of document.querySelectorAll(`img[src="${BLANK}"]`)) {
    image.dataset.tries = 0;
    retryCover(image);
  }
}
document.addEventListener("visibilitychange", () => document.hidden || retryCovers());
addEventListener("online", retryCovers);

// A cover in its frame, with what goes over it: a triangle under the pointer, bars while it plays.
function art(image) {
  const box = node("span", "art");
  box.append(image, node("i", "eq"));
  return box;
}

// The new cover fades in over the old one once it is loaded (src/ui/cover_fade.rs: .5 s, waits .8 s at most).
function swapCover(image, src) {
  if (!image.getAttribute("src") || still()) return void (image.src = src);
  const next = new Image();
  image.dataset.next = src;
  const go = () => {
    if (image.dataset.next !== src) return;
    delete image.dataset.next;
    const old = image.cloneNode();
    old.removeAttribute("id");
    old.className = "old";
    image.before(old);
    image.src = src;
    image.animate([{ opacity: 0 }, {}], { duration: 500, easing: "cubic-bezier(.645, .045, .355, 1)" }).finished.finally(() => old.remove());
  };
  next.onload = next.onerror = go;
  next.src = src;
  setTimeout(go, 800);
}

// How full each slider is, for the CSS that draws it; one that goes both ways fills from its middle.
function fillRanges() {
  for (const range of document.querySelectorAll('input[type="range"]')) {
    const [min, max] = [Number(range.min), Number(range.max)];
    const at = (100 * (range.value - min)) / (max - min || 1);
    const from = (100 * ((range.dataset.from ?? Math.max(min, 0)) - min)) / (max - min || 1);
    range.style.setProperty("--lo", Math.min(at, from) + "%");
    range.style.setProperty("--hi", Math.max(at, from) + "%");
  }
}
addEventListener("input", ({ target }) => {
  if (target.type !== "range") return;
  fillRanges();
  const out = target.dataset.setting && target.closest("label").querySelector("output");
  if (out) out.textContent = readout(target.dataset.setting, Number(target.value));
});
// A double click puts a slider in Settings back where it changes nothing (src/ui/pages.rs, slider_track_home).
addEventListener("dblclick", ({ target }) => {
  if (target.type !== "range" || !(target.dataset.setting || target.dataset.band)) return;
  target.value = target.dataset.from ?? Math.max(target.min, 0);
  target.dispatchEvent(new Event("input", { bubbles: true }));
  target.dispatchEvent(new Event("change", { bubbles: true }));
});

const compact = new Intl.NumberFormat("en-US", { notation: "compact", maximumFractionDigits: 1 });
const plays = (n) => (n ? compact.format(n) + " plays" : "");

// A song's title, with the explicit mark after it.
function titled(el, song) {
  el.textContent = song?.title || "";
  el.classList.toggle("marked", Boolean(song?.explicit));
  if (!song?.explicit) return;
  // Its own box, so a title cut short keeps the mark.
  el.replaceChildren(node("span", "", song.title));
  const mark = node("abbr", "explicit");
  mark.title = "Explicit";
  mark.setAttribute("aria-label", "Explicit");
  el.append(mark);
}

// A name inside a song's button that opens its page under a mouse; the song's menu has the same.
const mouse = matchMedia("(hover: hover) and (min-width: 721px)");
function link(text, kind, id, title) {
  const el = node("span", id ? "link" : "", text);
  if (id) el.addEventListener("click", (event) => {
    if (!mouse.matches || el.closest(".picking")) return;
    event.stopPropagation();
    open(kind, id, title);
  });
  return el;
}

function row(song, onTap, menu) {
  const item = node("li", "");
  item.dataset.by = artistIds(song).join(" ");
  const play = node("button", "song");
  play.type = "button";
  const image = node("img", song.round ? "round-art" : "");
  image.src = cover(song.id);
  image.alt = "";
  image.loading = "lazy";
  const words = node("span", "words");
  const by = song.by ? song.artists + " (added by " + song.by + ")" : song.artists;
  const name = node("span", "name");
  titled(name, song);
  const byline = node("span", "by");
  byline.append(link(by, "artist", song.artist_id, song.artists));
  if (song.plays) byline.append(node("span", "by-plays", (by ? " • " : "") + plays(song.plays)));
  byline.hidden = Boolean(song.own);
  const album = node("span", "album");
  album.append(link(song.album || "", "album", song.album_id, "Album"));
  words.append(name, byline);
  play.append(art(image), words, album, node("span", "plays", plays(song.plays)));
  play.addEventListener("click", onTap);
  item.append(play);
  const length = node("span", "length", song.duration ? clock(song.duration) : "");
  if (!menu) item.append(length);
  if (menu) {
    for (const [vote, label] of [["dislike", "Dislike"], ["like", "Like"]]) {
      const rater = node("button", "act rate");
      rater.type = "button";
      rater.dataset.song = song.id;
      rater.dataset.vote = vote;
      rater.setAttribute("aria-label", label + " " + song.title);
      rater.setAttribute("aria-pressed", String(ratings.get(song.id) === vote));
      // The "Hide the Dislike button" setting covers rows too.
      rater.hidden = vote === "dislike" && $("dislike").hidden;
      rater.append(icon(document.querySelector("#i-" + vote + " path").getAttribute("d")));
      rater.addEventListener("click", () => rate(song.id, ratings.get(song.id) === vote ? "none" : vote));
      item.append(rater);
    }
    const button = node("button", "act");
    button.type = "button";
    button.setAttribute("aria-label", "More for " + song.title);
    button.append(icon(MORE));
    button.addEventListener("click", menu);
    item.append(length, button);
  }
  return item;
}

// The account's picture on the top bar's button, as in the app; the figure stays without one.
async function accountPhoto() {
  const button = document.querySelector(".topbar .account");
  const { photo } = await api("photo").catch(() => ({}));
  button.querySelector("img")?.remove();
  if (!photo) return;
  const image = node("img", "");
  image.alt = "";
  image.src = "/api/cover/account?n=" + Date.now();
  image.addEventListener("error", () => image.remove());
  button.append(image);
}

function show(next) {
  const changed = state?.track?.id !== next.track?.id;
  const plugged = state && state.hdmi !== next.hdmi;
  state = next;
  if (plugged) hdmiChanged();
  heard = performance.now();
  phoneControls();
  if (wanted === state.playing) wanted = null;
  drawPlaying();
  if (state.rating && state.track && !sending.has(state.track.id) && ratings.get(state.track.id) !== state.rating) {
    ratings.set(state.track.id, state.rating);
    rated();
  }
  if (state.signed_in !== signedIn) {
    const first = signedIn === null;
    signedIn = state.signed_in;
    savedHere.clear();
    sidebar();
    accountPhoto();
    if (!$("v-library").hidden) library();
    if (!first) {
      // Home, Explore and Listen again differ by account.
      again = null;
      $("home").replaceChildren();
      $("explore").replaceChildren();
      if (!$("v-home").hidden) feed("home");
      if (!$("v-explore").hidden) feed("explore");
    }
  }
  const track = state.track;
  // The bar stays with nothing playing, as in the app: the volume, the output and the queue are on it. A phone has no room to spare.
  $("mini").hidden = !track && phone.matches;
  $("mini").classList.toggle("idle", !track);
  for (const button of $("mini").querySelectorAll("#mini-seek, .mini-song button, #bar-time, .play-toggle, [data-send]:not(.repeat)")) button.disabled = !track;
  if (!track && $("now").open) $("now").close();
  document.title = track && state.playing ? track.title + " - " + track.artists : "Nada Pi";
  if (track && changed) {
    swapCover($("cover"), largeCover(track.id));
    swapCover($("mini-cover"), cover(track.id));
  }
  document.documentElement.classList.toggle("tinted", Boolean(track));
  document.body.classList.toggle("loading", Boolean(state.loading));
  if (changed) for (const id of ["title", "mini-title"]) titled($(id), track);
  $("artists").disabled = !track?.artist_id;
  rated();
  if (!$("lyrics").hidden) follow();
  $("artists").textContent = state.loading ? "Loading…" : track ? track.artists : "";
  const by = state.loading ? "Loading…" : track ? [track.artists, track.album].filter(Boolean).join(" • ") : "";
  if ($("mini-artists").textContent !== by) {
    $("mini-artists").replaceChildren(...(state.loading || !track ? [by] : [link(track.artists, "artist", track.artist_id, track.artists), ...(track.album ? [" • ", link(track.album, "album", track.album_id, track.album)] : [])]));
  }
  const shown = !state.loading && track && state.quality?.text ? state.quality : null;
  for (const quality of [$("mini-quality"), $("now-quality")]) {
    quality.hidden = !shown;
    if (shown) {
      quality.textContent = shown.text;
      quality.title = shown.source ? "From " + shown.source : "From YouTube Music";
      quality.classList.toggle("lossless", shown.lossless);
      const other = versions().length > 1;
      quality.classList.toggle("pick", other);
      quality.disabled = !other;
      if (other) quality.title += ". Click to change the version.";
    }
  }
  barTime();
  $("duration").textContent = clock(state.duration);
  if (!seeking) {
    for (const bar of [$("seek"), $("mini-seek")]) {
      bar.max = Math.max(1, Math.floor(state.duration));
      bar.value = state.position;
    }
    $("position").textContent = clock(state.position);
    played();
  }
  for (const slider of [$("volume"), $("bar-volume")]) {
    if (document.activeElement !== slider && !volumeBusy) slider.value = state.volume;
  }
  for (const button of document.querySelectorAll('[data-send="repeat"]')) {
    button.classList.toggle("on", state.repeat !== "off");
    button.classList.toggle("one", state.repeat === "one");
    button.setAttribute("aria-label", "Repeat: " + state.repeat);
  }
  $("bar-repeat-icon").setAttribute("href", state.repeat === "one" ? "#i-repeat-one" : "#i-repeat");
  volumeIcon();
  fillRanges();
  // Once, or each poll would keep it up for good.
  if (state.error && state.error !== shownError) say(state.error, 8000);
  shownError = state.error;
  if (state.downloading) say(state.downloading, 0);
  else if (downloading) say("Downloads finished");
  downloading = state.downloading;
  jam(state.jam);
  hiddenChanged();
  ownSound();

  const songs = state.queue.map((s) => s.id + (s.by || "") + (s.skipped ? "-" : "")).join();
  const key = state.index + " " + songs;
  if (key !== shownQueue && !drag) {
    $("queue").classList.toggle("settled", $("queue").childElementCount > 0);
    if (picks && !shownQueue.endsWith(" " + songs)) picks = new Set(); // their places are other songs' now
    const { scrollTop } = $("queue");
    shownQueue = key;
    $("queue-empty").hidden = state.queue.length > 0;
    $("queue").replaceChildren(...state.queue.map((song, i) => {
      const current = i === state.index;
      const item = row(song, (event) => (picks ? pick(i, event.shiftKey) : current ? togglePlay() : send("play", { index: i, is: song.id })), () => songMenu(song, [...queueMoves(i, song.id), ...(current ? [] : [["Remove from queue", () => send("queue/remove", { items: [{ index: i, id: song.id }] })]])], true));
      item.classList.toggle("skipped", Boolean(song.skipped));
      item.dataset.queued = "";
      item.classList.toggle("current", current);
      if (!current) {
        // Under the pointer the song's length gives way to an X (src/ui/shell.rs, queue rows).
        const drop = node("button", "act drop");
        drop.type = "button";
        drop.setAttribute("aria-label", "Remove " + song.title + " from the queue");
        drop.append(icon(CROSS));
        drop.addEventListener("click", () => send("queue/remove", { items: [{ index: i, id: song.id }] }));
        item.querySelector(".length").after(drop);
      }
      return item;
    }));
    // Another song brings the list to it, what has played above it; else the list stays put.
    if (changed) showCurrent();
    else $("queue").scrollTop = scrollTop;
    drawPicks();
    loadRatings();
  }
}

function showCurrent() {
  const list = $("queue");
  const at = list.querySelector(".current");
  if (at) list.scrollTop = at.offsetTop - (at.offsetParent === list ? 0 : list.offsetTop);
}

// What the bar says of the time: how far it is, or with a click how long it still takes.
function barTime() {
  const at = seeking ? Number($("mini-seek").value) : state.position;
  const left = localStorage.getItem("time-left") === "1" && state.duration > 0;
  $("bar-time").textContent = (left ? "-" + clock(Math.max(0, Math.round(state.duration) - Math.floor(at))) : clock(at)) + " / " + clock(state.duration);
  $("bar-time").title = left ? "Show time played" : "Show time remaining";
}

// Picking songs out of the queue: their places while it lasts, else null.
let picks = null;
let lastPick = 0;
function pick(i, run) {
  if (run) for (let at = Math.min(i, lastPick); at <= Math.max(i, lastPick); at++) picks.add(at);
  else if (!picks.delete(i)) picks.add(i);
  lastPick = i;
  drawPicks();
}

function drawPicks() {
  const { queue } = state;
  if (!queue.length) picks = null;
  $("queue").classList.toggle("picking", Boolean(picks));
  [...$("queue").children].forEach((item, i) => {
    const button = item.querySelector(".song");
    item.classList.toggle("picked", Boolean(picks?.has(i)));
    if (picks) button.setAttribute("aria-pressed", String(picks.has(i)));
    else button.removeAttribute("aria-pressed");
  });
  $("queue-picks").hidden = !picks;
  $("picks-count").textContent = picks?.size ? picks.size + " selected" : "Select songs";
  $("picks-save").hidden = !picks?.size || !signedIn;
  $("picks-remove").hidden = !picks?.size;
  $("queue-select").hidden = !queue.length;
  $("queue-save").hidden = Boolean(picks) || !signedIn || !queue.length;
  $("queue-clear").hidden = Boolean(picks) || queue.length < 2;
  $("queue-select").setAttribute("aria-pressed", String(Boolean(picks)));
  const all = picks && picks.size === queue.length ? "Select none" : "Select all";
  $("picks-all").title = all;
  $("picks-all").setAttribute("aria-label", all);
}

// For a finger or the keyboard, which can't drag.
const queueMoves = (from, id) => [
  ...(from > 0 ? [["Move up", () => send("queue/move", { from, to: from - 1, id })]] : []),
  ...(from < state.queue.length - 1 ? [["Move down", () => send("queue/move", { from, to: from + 1, id })]] : []),
];

// A mouse drags a song to another place in the queue or in one's own playlist, and from any list
// onto a playlist in the side menu (src/ui/row_drag.rs). Rows are all as high, so each place is one
// step from the next; only transforms move until the list has its new order.
let drag = null;
addEventListener("dragstart", (event) => event.target.closest?.(".songs") && event.preventDefault()); // the cover, by itself
addEventListener("pointerdown", (event) => {
  if (drag || event.pointerType !== "mouse" || event.button || !event.target.closest?.(".song")) return;
  const item = event.target.closest(".songs > li");
  const list = item?.parentNode;
  const queued = list?.id === "queue";
  const items = queued ? [...list.children] : list && [...list.children].filter((one) => one.track && !one.hidden);
  const from = items?.indexOf(item) ?? -1;
  if (from < 0 || (queued ? picks : list.classList.contains("picking"))) return;
  const song = queued ? state.queue[from] : item.track;
  const sorts = items.length > 1 && (queued || Boolean(list.dropAt));
  if (!song || (!sorts && !myLists.length)) return;
  const scroller = queued ? list : phone.matches ? document.scrollingElement : $("v-page");
  drag = { list, scroller, queued, sorts, song, item, items, from, to: from, y: event.clientY, x: event.clientX, top: scroller.scrollTop, step: sorts ? items[1].offsetTop - items[0].offsetTop : 0, on: false };
});
function dragTo() {
  const { sorts, item, items, from, step, top, y, at, scroller, ghost, left } = drag;
  ghost.style.transform = "translate(" + (left + 14) + "px, " + (at + 10) + "px)";
  // Over a playlist that takes it, it goes there instead.
  const over = document.elementFromPoint(left, at)?.closest("#side-playlists > li");
  const take = over && /^(PL|LM$)/.test(over.dataset.list) ? over : null;
  if (take !== drag.take) {
    drag.take?.classList.remove("takes");
    take?.classList.add("takes");
    drag.take = take;
  }
  if (!sorts) return void ghost.classList.add("on");
  // Up to 40 beside the list still counts, as in the app.
  const box = drag.list.getBoundingClientRect();
  const out = Boolean(take) || left < box.left - 40 || left > box.right + 40;
  ghost.classList.toggle("on", out);
  const by = out ? 0 : Math.min((items.length - 1 - from) * step, Math.max(-from * step, at - y + scroller.scrollTop - top));
  drag.to = from + Math.round(by / step);
  item.style.transform = "translateY(" + by + "px)";
  items.forEach((other, i) => {
    if (other === item) return;
    const shift = i > from && i <= drag.to ? -step : i < from && i >= drag.to ? step : 0;
    const want = shift ? "translateY(" + shift + "px)" : "";
    if (other.style.transform !== want) other.style.transform = want;
  });
}
// Near an end of the list, it scrolls along.
function dragScroll() {
  if (!drag?.on) return;
  const { scroller, sorts, take } = drag;
  const box = scroller === document.scrollingElement ? { top: 0, bottom: innerHeight } : scroller.getBoundingClientRect();
  const over = drag.at < box.top + 40 ? drag.at - box.top - 40 : drag.at > box.bottom - 40 ? drag.at - box.bottom + 40 : 0;
  if (over && sorts && !take) {
    scroller.scrollTop += Math.max(-12, Math.min(12, over / 3));
    dragTo();
  }
  requestAnimationFrame(dragScroll);
}
addEventListener("pointermove", (event) => {
  if (!drag || drag.ended) return;
  if (!event.buttons) return dragEnd(false); // let go outside the window
  [drag.left, drag.at] = [event.clientX, event.clientY];
  if (!drag.on) {
    if (Math.hypot(event.clientX - drag.x, event.clientY - drag.y) < 6) return;
    drag.on = true;
    drag.ghost = node("div", "drag-ghost", drag.song.title);
    document.body.append(drag.ghost);
    drag.list.classList.add("sorting", "settled");
    drag.item.classList.add(drag.sorts ? "dragged" : "lifted", "held");
    requestAnimationFrame(dragScroll);
  }
  dragTo();
});
async function dragEnd(drop) {
  const { list, queued, sorts, song, item, items, from, to, step, on, ghost, take } = drag;
  if (!on) return void (drag = null);
  // The click that ends a drag isn't one on the row.
  const stop = (event) => event.stopPropagation() || event.preventDefault();
  addEventListener("click", stop, { capture: true, once: true });
  setTimeout(() => removeEventListener("click", stop, { capture: true }));
  [drag.on, drag.ended] = [false, true];
  ghost.remove();
  take?.classList.remove("takes");
  if (drop && take) {
    const goal = myLists.find((one) => one.id === take.dataset.list);
    if (goal?.id === "LM") rate(song.id, "like");
    else if (goal) saveSongs([song], goal.id, goal.title);
  }
  item.classList.remove("held", "lifted");
  const moved = sorts && drop && !take && to !== from;
  item.style.transform = moved ? "translateY(" + (to - from) * step + "px)" : "";
  if (!moved) for (const other of items) other.style.transform = "";
  // It glides to its place first, then the list is drawn in its new order.
  if (sorts) await new Promise((done) => setTimeout(done, still() ? 0 : 163));
  drag = null;
  const settle = () => {
    list.classList.remove("sorting");
    item.classList.remove("dragged");
    for (const other of items) other.style.transform = "";
  };
  if (!moved) return settle();
  if (queued) {
    await send("queue/move", { from, to, id: song.id });
    return settle();
  }
  // Drawn in the new order as the shifts go, or the rows would jump.
  const done = list.dropAt?.(song, items[to].track);
  settle();
  return done;
}
addEventListener("pointerup", () => drag && !drag.ended && dragEnd(true));
addEventListener("pointercancel", () => drag && !drag.ended && dragEnd(false));
addEventListener("keydown", (event) => {
  if (event.key !== "Escape" || !drag?.on) return;
  event.preventDefault();
  event.stopPropagation();
  dragEnd(false);
}, true);

$("queue-select").addEventListener("click", () => {
  picks = picks ? null : new Set();
  drawPicks();
});
$("picks-done").addEventListener("click", () => {
  picks = null;
  drawPicks();
});
$("picks-all").addEventListener("click", () => {
  picks = new Set(picks.size === state.queue.length ? [] : state.queue.keys());
  drawPicks();
});
const pickedSongs = () => [...picks].sort((a, b) => a - b).map((i) => state.queue[i]);
$("picks-save").addEventListener("click", () => saveMenu(pickedSongs()));
$("queue-save").addEventListener("click", () => saveMenu(state.queue));
$("picks-remove").addEventListener("click", async () => {
  // The song playing stays: the player sees to that.
  const items = [...picks].map((index) => ({ index, id: state.queue[index].id }));
  picks = null;
  await send("queue/remove", { items });
  drawPicks();
});
$("queue-clear").addEventListener("click", async () => {
  if (await ask("Clear the queue? The song playing stays.", "Clear")) send("queue/clear", {});
});

let commands = 0; // a state asked for before one of these ended may be older than its answer
async function send(path, body) {
  try {
    say("");
    const data = await api(path, body).finally(() => commands++);
    if (data.queue) show(data);
    return true;
  } catch (error) {
    say(error.message, 8000);
    return false;
  }
}

// On a phone, a silent sound has the browser offer its media controls (notification and
// lock screen) for what the Pi plays. It needs one tap on the page first.
const quiet = "mediaSession" in navigator && matchMedia("(pointer: coarse)").matches && !["localhost", "127.0.0.1"].includes(location.hostname) ? new Audio("/silence.wav") : null;
let shownOnPhone = "";

function phoneControls() {
  if (!quiet || !state.track) return;
  const media = navigator.mediaSession;
  if (shownOnPhone !== state.track.id) {
    shownOnPhone = state.track.id;
    media.metadata = new MediaMetadata({ title: state.track.title, artist: state.track.artists, album: state.track.album || "", artwork: [{ src: largeCover(state.track.id), sizes: "544x544" }] });
  }
  if (!state.playing) quiet.pause();
  else if (quiet.paused) quiet.play().catch(() => {}); // refused until the page is tapped
  media.playbackState = state.playing ? "playing" : "paused";
  if (state.duration > 0) media.setPositionState?.({ duration: state.duration, position: Math.min(state.position, state.duration) });
}

if (quiet) {
  quiet.loop = true;
  for (const [action, path] of [["play", "resume"], ["pause", "pause"], ["previoustrack", "prev"], ["nexttrack", "next"]]) {
    navigator.mediaSession.setActionHandler(action, () => send(path, {}));
  }
  navigator.mediaSession.setActionHandler("seekto", (event) => send("seek", { position: event.seekTime }));
}

let lost = 0; // polls in a row that got no answer
let pollTimer, polled = 0;
async function poll() {
  polled = Date.now();
  // A phone with the screen off keeps looking while it shows the controls.
  if (!document.hidden || (quiet && !quiet.paused)) {
    try {
      const before = commands;
      const next = await api("state", undefined, AbortSignal.timeout?.(10000));
      // Back after the Pi was away (a restart or an update): load the page again, it may be new.
      if (lost >= 3) return location.reload();
      if (lost) {
        retryCovers();
        say("");
      }
      lost = 0;
      if (before === commands) show(next);
    } catch (error) {
      lost++;
      say(lost < 3 ? error.message : "Reconnecting to the player…", lost < 3 ? 8000 : 0);
    }
  }
  // Quick while a song is on its way, so the bar and the title do not trail behind it.
  clearTimeout(pollTimer); // one chain of looks, however many started this one
  pollTimer = setTimeout(poll, lost ? 2000 : state?.loading ? 250 : 1000);
}

// A hidden page's timers are slowed to as little as one a minute, but a playing sound's events are not:
// without this the phone's controls stay on a song that has ended.
quiet?.addEventListener("timeupdate", () => document.hidden && Date.now() - polled > 1500 && poll());

// The player only queues from the list it answered last; a row from an older list starts radio.
async function play(id) {
  if (!(await send("play", { id }))) send("radio", { id });
}

// What stands over a list of songs (src/ui/find.rs, and selection_bar in src/ui/pages.rs): Sort,
// "Find in this list" and Select. `key` is what its order is remembered by; an album has none.
// `own`: the name of the list's own order; `newest`: that starts with the newest.
const fold = (text) => (text || "").normalize("NFD").replace(/\p{M}/gu, "").toLowerCase();
const sorts = () => JSON.parse(localStorage.getItem("sorts") || "{}");
function keepSort(key, sort) {
  const { [key]: old, ...rest } = sorts();
  localStorage.setItem("sorts", JSON.stringify(Object.fromEntries([...(sort ? [[key, sort]] : []), ...Object.entries(rest)].slice(0, 100))));
}
function sortButton(key, choices, changed) {
  const button = action("Sort", () => menu("Sort", choices.map(([sort, name]) => {
    const choice = node("button", "choice", name);
    choice.type = "button";
    choice.setAttribute("aria-pressed", String((sorts()[key] || "") === sort));
    choice.addEventListener("click", () => {
      $("menu").close();
      keepSort(key, sort);
      label();
      changed();
    });
    return choice;
  })));
  const label = () => {
    const sort = sorts()[key];
    button.textContent = sort ? "Sort: " + choices.find(([name]) => name === sort)?.[1] : "Sort";
  };
  label();
  return button;
}
// Songs without an artist, album or length go last; those alike keep the list's own order.
function sortSongs(songs, sort) {
  if (sort === "reversed") return [...songs].reverse();
  if (sort === "duration") return [...songs].sort((a, b) => (a.duration ?? Infinity) - (b.duration ?? Infinity) || 0);
  if (!sort) return [...songs];
  const keyed = songs.map((song) => {
    const by = sort === "title" ? "" : sort === "artist" ? song.artists : song.album;
    return [sort !== "title" && !by ? 1 : 0, fold(by), fold(song.title), song];
  });
  const at = (a, b, i) => (a[i] < b[i] ? -1 : a[i] > b[i] ? 1 : 0);
  return keyed.sort((a, b) => at(a, b, 0) || at(a, b, 1) || at(a, b, 2)).map((entry) => entry[3]);
}
function songTools(list, data, { key, own = "Custom order", newest, remove }) {
  const { tracks } = data;
  // Sorted once all of it is here: until then it plays as it arrives.
  const sort = () => (key && !data.more ? sorts()[key] || "" : "");
  const order = () => sortSongs(tracks, sort());
  const rows = () => [...list.children].filter((item) => item.track);
  const box = node("div", "list-tools");
  const count = node("span", "", "");
  const find = node("input", "");
  find.type = "search";
  find.placeholder = "Find in this list";
  find.setAttribute("aria-label", "Find in this list");
  find.autocomplete = "off";
  const field = node("label", "find");
  const clear = node("button", "round", "");
  clear.type = "button";
  clear.setAttribute("aria-label", "Clear");
  clear.append(icon(CROSS));
  clear.addEventListener("click", () => {
    find.value = "";
    find.dispatchEvent(new Event("input"));
    find.focus();
  });
  field.append(icon(document.querySelector("#i-search path").getAttribute("d")), find, count, clear);
  find.addEventListener("input", () => {
    // Nothing stays picked that can't be seen.
    for (const item of rows()) item.classList.remove("picked");
    draw();
  });
  const sorter = key && sortButton(key, [["", own], ...(newest ? [["reversed", "Oldest first"]] : []), ["title", "Title"], ["artist", "Artist"], ["album", "Album"], ["duration", "Duration"]], () => draw());
  box.append(...(sorter ? [sorter] : []), field);
  const select = action("Select", () => (list.classList.contains("picking") ? stopPicking() : startPicking(list, { tracks, select, remove })));

  // Puts the rows in the order asked for and hides those that don't match.
  function draw() {
    const words = fold(find.value).split(/\s+/).filter(Boolean);
    const all = rows();
    const at = new Map(all.map((item) => [item.track, item]));
    const sorted = order().map((song) => at.get(song)).filter(Boolean);
    if (sorted.some((item, i) => item !== all[i])) {
      list.classList.add("settled");
      list.prepend(...sorted);
    }
    let found = 0;
    for (const item of sorted) {
      const { track } = item;
      const hit = words.every((word) => (item.words ??= fold(track.title + " " + track.artists + " " + (track.album || ""))).includes(word));
      item.hidden = !hit;
      if (hit) found++;
    }
    if (list.classList.contains("numbered")) {
      let last = 0;
      tracks.forEach((song, i) => {
        const item = at.get(song);
        if (!item || item.hidden) return;
        item.style.counterIncrement = "n " + (i + 1 - last);
        last = i + 1;
      });
    }
    if (sorter) sorter.hidden = Boolean(data.more);
    // Only one's own whole playlist, in its own order.
    const movable = data.move && !data.more && !sort() && !words.length && tracks.every((song) => song.set_id);
    list.dropAt = movable ? (song, at) => data.move(song, tracks.indexOf(at)) : null;
    // Short lists are easy enough to look through.
    field.hidden = sorted.length < 12 && !find.value;
    count.textContent = words.length ? found + " of " + sorted.length : "";
    clear.hidden = !find.value;
    drawPicked();
  }
  // From a song on, in the order shown. The player goes by the list it answered last: after
  // another search or page elsewhere it is told the whole of this one.
  async function start(song) {
    const songs = order();
    const at = songs.indexOf(song), from = songs.length > 5000 ? at : 0; // the player takes 5,000
    // Named, so the player knows how far this playlist was played.
    const list = key && data.id ? { list: data.id } : {};
    const whole = () => send("play_list", { ids: songs.slice(from, from + 5000).map((s) => s.id), index: at - from, ...list });
    const one = () => send("play", { id: song.id, ...list });
    if (sort()) return whole();
    return data.more || data.by?.length ? (await one()) || whole() : (await whole()) || one();
  }
  return { box, select, start, draw, order, sort };
}

// Picking songs out of a page's list: a bar over its foot says what to do with them.
let picking = null;
function startPicking(list, { tracks, select, remove }) {
  stopPicking();
  const bar = node("div", "queue-picks list-picks");
  bar.setAttribute("role", "group");
  bar.setAttribute("aria-label", "Selected songs");
  const count = node("b", "", "");
  count.setAttribute("aria-live", "polite");
  const picked = () => [...list.children].filter((item) => item.track && item.classList.contains("picked")).map((item) => item.track);
  const button = (label, run) => {
    const el = action(label, () => {
      const songs = picked();
      if (label !== "Select all") stopPicking();
      run(songs);
    });
    el.title = label;
    el.setAttribute("aria-label", label);
    if (el.lastChild.nodeType === 3) el.lastChild.replaceWith(node("span", "", label));
    return el;
  };
  const needs = [
    button("Add to playlist", (songs) => saveMenu(songs)),
    ...(remove ? [button("Remove from playlist", remove)] : []),
    button("Like", (songs) => {
      const rating = allLiked(songs) ? "none" : "like";
      each(songs, "like", (song) => ({ id: song.id, rating }), rating === "like" ? "Liked" : "Removed from your likes");
    }),
    button("Add to queue", async (songs) => (await send("queue", { ids: songs.map((song) => song.id), next: false })) && say("Added to queue")),
    button("Download", (songs) => send("download_list", { ids: songs.map((s) => s.id), title: "" })),
  ];
  needs[0].classList.add("primary");
  const all = button("Select all", () => {
    const shown = [...list.children].filter((item) => item.track && !item.hidden);
    const on = !shown.every((item) => item.classList.contains("picked"));
    for (const item of shown) item.classList.toggle("picked", on);
    drawPicked();
  });
  const done = node("button", "round", "");
  done.type = "button";
  done.title = "Done selecting";
  done.setAttribute("aria-label", "Done selecting");
  done.append(icon(CROSS));
  done.addEventListener("click", stopPicking);
  bar.append(count, ...needs, all, done);
  let last = null;
  const tap = (event) => {
    const item = event.target.closest("li");
    if (!item?.track) return;
    event.preventDefault();
    event.stopPropagation();
    const shown = [...list.children].filter((one) => one.track && !one.hidden);
    const [from, to] = [shown.indexOf(last), shown.indexOf(item)];
    if (event.shiftKey && from >= 0) for (const one of shown.slice(Math.min(from, to), Math.max(from, to) + 1)) one.classList.add("picked");
    else item.classList.toggle("picked");
    last = item;
    drawPicked();
  };
  list.addEventListener("click", tap, true);
  list.classList.add("picking");
  picking = { list, select, bar, count, needs, all, tap, picked, like: needs.find((el) => el.title === "Like") };
  document.querySelector("main").append(bar);
  select.lastChild.textContent = "Done";
  drawPicked();
}
const allLiked = (songs) => songs.length > 0 && songs.every((song) => ratings.get(song.id) === "like");
function drawPicked() {
  if (!picking) return;
  const { like, picked } = picking;
  like.lastChild.textContent = like.title = allLiked(picked()) ? "Remove like" : "Like";
  like.setAttribute("aria-label", like.title);
  const { list, count, needs, all } = picking;
  const shown = [...list.children].filter((item) => item.track && !item.hidden);
  let n = 0;
  for (const item of shown) {
    const on = item.classList.contains("picked");
    if (on) n++;
    item.querySelector(".song").setAttribute("aria-pressed", String(on));
  }
  // The word gives way on a phone, for the number and the buttons.
  count.replaceChildren(...(n ? [node("span", "word", "Selected: "), String(n)] : ["Select songs"]));
  for (const button of needs) button.hidden = !n;
  all.lastChild.textContent = all.title = n && n === shown.length ? "Select none" : "Select all";
  all.setAttribute("aria-label", all.title);
}
function stopPicking() {
  if (!picking) return;
  const { list, select, bar, tap } = picking;
  picking = null;
  bar.remove();
  list.removeEventListener("click", tap, true);
  list.classList.remove("picking");
  for (const item of list.children) {
    item.classList.remove("picked");
    item.querySelector(".song")?.removeAttribute("aria-pressed");
  }
  select.lastChild.textContent = "Select";
}
addEventListener("keydown", (event) => {
  if (event.key === "Escape" && picking && !document.querySelector("dialog[open]")) stopPicking();
});
addEventListener("keydown", (event) => {
  if (!event.ctrlKey && !event.metaKey || !event.shiftKey || event.key.toLowerCase() !== "f" || document.querySelector("dialog[open]")) return;
  const find = [...document.querySelectorAll(".find input")].find((input) => input.offsetParent);
  if (!find) return;
  event.preventDefault();
  find.focus();
  find.select();
});
// One request a song; it stops at the first that fails, which says why.
async function each(songs, path, body, done) {
  for (const [i, song] of songs.entries()) {
    if (!(await send(path, body(song)))) return false;
    if (path === "like") ratings.set(song.id, body(song).rating);
    say(i + 1 < songs.length ? i + 1 + " of " + songs.length + "…" : done);
  }
  rated();
  return true;
}

async function download(song) {
  say("Downloading " + song.title + "…");
  try {
    await api("download", { id: song.id });
    say("Downloaded " + song.title);
  } catch (error) {
    say(error.message, 8000);
  }
}

async function removeDownload(song) {
  const load = loads;
  if (!(await send("delete_download", { id: song.id }))) return;
  if (!$("v-library").hidden) library();
  else if (pages.length && load === loads) page();
}

async function account() {
  try {
    const { channels, listenbrainz, lastfm, lastfm_available, discord } = await api("account");
    outputs();
    $("fm-state").textContent = lastfm ? "Scrobbling what you play to " + lastfm + "’s profile." : "Scrobble what you play to your Last.fm profile.";
    // A build without an API key cannot use Last.fm: no row for it.
    $("fm").hidden = !lastfm && !lastfm_available;
    $("fm-connect").hidden = Boolean(lastfm);
    $("fm-disconnect").hidden = !lastfm;
    if (lastfm) $("fm-link").hidden = true;
    $("dc-state").textContent = discord.error || (discord.name ? "Connected as " + discord.name + "." : "Show what you play on your Discord profile.");
    $("dc-connect").hidden = Boolean(discord.name);
    $("dc-disconnect").hidden = $("dc-switches").hidden = !discord.name;
    $("dc-link").hidden = !discord.code;
    if (discord.code) {
      $("dc-link").firstElementChild.href = discord.url;
      $("dc-link").lastElementChild.textContent = discord.code;
    }
    for (const input of document.querySelectorAll("[data-discord]")) input.checked = discord[input.dataset.discord];
    $("channels").replaceChildren(...channels.map((channel, i) => new Option(channel.name, i, false, channel.current)));
    if (!channels.some((channel) => channel.current)) $("channels").selectedIndex = -1;
    $("channels").onchange = async () => {
      say("Switching…");
      if (await send("channel", { page_id: channels[$("channels").value].page_id })) {
        again = null;
        $("home").replaceChildren();
        $("explore").replaceChildren();
        accountPhoto();
      }
      account();
    };
    $("account-name").textContent = channels.find((channel) => channel.current)?.name || "YouTube Music";
    $("account-state").textContent = channels.length ? "Signed in with Google. Your home feed, library and likes come from this account." : "Not signed in. Sign in from Library.";
    $("channel-row").hidden = channels.length < 2 && channels.every((channel) => channel.current);
    $("signout").hidden = !channels.length;
    $("lb-state").textContent = listenbrainz ? "Sending what you play to " + listenbrainz + "’s profile." : "Send what you play to your ListenBrainz profile.";
    $("lb-connect").hidden = Boolean(listenbrainz);
    $("lb-form").hidden = Boolean(listenbrainz);
    $("lb-disconnect").hidden = !listenbrainz;
  } catch (error) {
    say(error.message, 8000);
  }
}

// The entries of song_actions in src/ui/widgets.rs, in its order. `extra`: a list's own.
function songMenu(song, extra = [], queued = false) {
  const rating = ratings.get(song.id);
  const saved = savedHere.get(song.id) ?? song.saved;
  const wide = matchMedia("(min-width: 721px)").matches;
  const choices = [
    [rating === "like" ? "Remove like" : "Like song", () => rate(song.id, rating === "like" ? "none" : "like")],
    ["Dislike song", () => rate(song.id, rating === "dislike" ? "none" : "dislike")],
    // Only once the player can: an older one has no list of them.
    ...(state.hidden_songs ? [songHidden(song.id) ? ["Unhide song", () => hideSong(song, false)] : ["Hide song", () => hideSong(song, true)]] : []),
    ...hideChoice(song),
    ["Add to playlist", () => saveMenu(song)],
    ...(queued ? [] : extra),
    ...(typeof song.saved === "boolean" ? [saved ? ["Remove from library", () => saveSong(song, false)] : ["Save to library", () => saveSong(song, true)]] : []),
    ["Copy link", () => copy("https://music.youtube.com/watch?v=" + encodeURIComponent(song.id), "Link copied")],
    tab === "library" && (pages.length ? pages.at(-1).kind === "downloads" : libTab === "downloads") ? ["Delete from downloads folder", () => removeDownload(song)] : ["Download", () => download(song)],
    ["Play next", async () => {
      if (await send("queue", { id: song.id, next: true })) say("Playing next");
    }],
    ...(queued ? extra : [["Add to queue", () => send("queue", { id: song.id })]]),
    ["Start radio", () => send("radio", { id: song.id })],
    ...(song.album_id ? [["Go to album", () => open("album", song.album_id, "Album")]] : []),
    ...(song.artist_id ? [["Go to artist", () => open("artist", song.artist_id, song.artists)]] : []),
    ...(song.upload ? [["Delete upload", () => deleteUpload(song)]] : []),
  ];
  const buttons = choices.map(([label, run]) => {
    const button = node("button", "choice");
    button.type = "button";
    const heart = ["Like song", "Remove like"].includes(label);
    if (heart || label === "Dislike song") button.setAttribute("aria-pressed", String(rating === (heart ? "like" : "dislike")));
    if (heart) button.dataset.like = "";
    if (["Play next", "Go to album", "Go to artist", "Delete upload"].includes(label)) button.dataset.part = label.slice(0, 5); // each part starts under a line
    if (label === "Copy link") button.dataset.copy = ""; // Pin to Listen again goes above it
    button.append(icon(MENU_ICONS[label] || ""), node("span", "", label));
    button.addEventListener("click", () => {
      $("menu").close();
      run();
    });
    return button;
  });
  // As the phone app: the three used most as tiles, the rest as a list.
  const quick = node("div", "quick");
  // A wide screen has one plain list, in the order above.
  if (!wide) quick.append(...buttons.filter((_, i) => ["Play next", "Add to playlist", "Copy link"].includes(choices[i][0])));
  else for (const part of ["Play ", "Go to", "Delet"]) buttons.find((b) => b.dataset.part === part)?.classList.add("ruled");
  menu(song.title, [...(song.artists ? [node("p", "hint", song.artists)] : []), quick, ...buttons.filter((b) => b.parentNode !== quick)]);
}

// Hide artist, or Unhide with the one a song is hidden by.
function hideChoice(song) {
  const ids = artistIds(song);
  const by = hiddenBy(ids);
  if (by) return [["Unhide artist", () => hideArtist(by.ids, false)]];
  // The one Go to artist opens.
  return ids.length ? [["Hide artist", () => hideArtist([song.artist_id || ids[0]], true, song.artists)]] : [];
}
async function hideSong({ id, title }, on) {
  if (await send("hide_song", { id, title, on })) say(on ? title + " is hidden. Bring it back in Settings, Content & ratings." : "");
}
async function saveSong(song, on) {
  say("Saving…");
  if (!(await send("save_library", { kind: "song", id: song.id, on }))) return;
  savedHere.set(song.id, on);
  say(on ? "Saved to your library" : "Removed from your library");
}
async function deleteUpload({ id, title }) {
  if (!(await ask("“" + title + "” is deleted from your YouTube Music uploads. This can't be undone.", "Delete"))) return;
  if ((await send("upload/delete", { id })) && !$("v-library").hidden && libTab === "uploads") library();
}
async function hideArtist(ids, on, name) {
  if (await send("hide_artist", { ids, on, name })) say(on ? hiddenBy(ids).name + " is hidden. Bring them back in Settings, Content & ratings." : "");
}

// Lucide, as in the app's menus and buttons.
const MENU_ICONS = {
  "Select": "M13 4h8v2h-8zm0 7h8v2h-8zm0 7h8v2h-8zM6 9.4 2.300 5.700l1.400-1.400L6 6.600l3.800-3.800 1.400 1.400zm0 12-3.700-3.700 1.400-1.400L6 18.600l3.800-3.800 1.400 1.400z",
  get "Select all"() { return this.Select; },
  "New playlist": "M11 4h2v7h7v2h-7v7h-2v-7H4v-2h7z",
  "Hide artist": "M4 5h16v2H4zm0 6h9v2H4zm0 6h9v2H4zm11.4-3.6 1.4-1.4 2.2 2.2 2.2-2.2 1.4 1.4-2.2 2.2 2.2 2.2-1.4 1.4-2.2-2.2-2.2 2.2-1.4-1.4 2.2-2.2z",
  get "Hide song"() { return this["Hide artist"]; },
  get "Unhide song"() { return this["Unhide artist"]; },
  get "Delete upload"() { return this["Delete from downloads folder"]; },
  get "Delete playlist"() { return this["Delete from downloads folder"]; },
  get "Share"() { return this["Copy link"]; },
  get "Pin playlist"() { return this["Pin to Listen again"]; },
  get "Unpin playlist"() { return this["Unpin from Listen again"]; },
  "Upload music": "M11 16V7.900l-2.600 2.600L7 9l5-5 5 5-1.400 1.500L13 7.900V16zM5 20q-1 0-1-1v-4h2v3h12v-3h2v4q0 1-1 1z",
  "Resume": "M12 3a9 9 0 1 0 9 9h-2a7 7 0 1 1-2.300-5.200L14 9.500h7v-7l-2.800 2.800A9 9 0 0 0 12 3zm-1 4v5.600l4.300 2.500 1-1.700-3.300-1.900V7z",
  "Unhide artist": "M4 5h16v2H4zm0 6h9v2H4zm0 6h9v2H4zm14-5h2v3h3v2h-3v3h-2v-3h-3v-2h3z",
  "Add to queue": "M2.8 4Q2.5 4.1 2.3 4.3Q1.9 4.7 2 5.2Q2.1 5.7 2.5 5.9L2.7 6H16.2L16.4 5.9Q16.5 5.8 16.8 5.7Q16.9 5.6 16.9 5.5Q16.9 5.4 16.9 5.2Q17 4.8 16.9 4.5Q16.8 4.2 16.4 4.1L16.2 4H9.6Q3 4 2.8 4ZM20.8 4Q20.6 4.1 20.6 4.1Q20.4 4.2 20.2 4.3Q20.1 4.5 20.1 4.6Q20.1 4.8 20.1 5.3V12.6L19.8 12.4Q19.3 12.2 18.8 12.1Q18.6 12 18.1 12Q17.5 12 17.2 12.1Q16.1 12.3 15.3 13Q14.5 13.7 14.2 14.7Q14 15.2 14 15.9Q14 16.6 14.2 17.2Q14.5 18.1 15.1 18.8Q15.9 19.6 16.9 19.9Q18.1 20.1 19.1 19.8Q20.1 19.6 20.9 18.8Q21.6 18.1 21.8 17.2L21.8 17.2Q21.9 16.9 21.9 16.6Q22.1 16.2 22.1 15.1V5.6Q22.1 4.8 21.9 4.7Q21.8 4.3 21.6 4.1Q21.2 4 20.8 4ZM2.7 11Q2.5 11.1 2.3 11.2Q2.2 11.4 2.1 11.6Q2 11.7 2 12Q2 12.3 2.1 12.4Q2.1 12.6 2.3 12.7Q2.4 12.8 2.5 12.9L2.7 13H11.2L11.3 12.9Q11.8 12.8 11.9 12.4Q12 12.3 12 12Q12 11.8 11.9 11.8Q11.9 11.7 11.9 11.6Q11.8 11.4 11.8 11.3Q11.5 11.1 11.4 11.1Q11.2 11 10.8 11H7Q2.8 11 2.7 11ZM18.4 14.1Q18.9 14.2 19.4 14.6Q19.8 14.9 19.8 15.2Q20.1 15.6 20.1 16Q20.1 16.9 19.3 17.5Q18.8 18 18.1 18Q17.2 18 16.8 17.5Q15.9 16.8 16 15.8Q16 15.4 16.2 15.1Q16.4 14.9 16.6 14.6Q16.9 14.3 17.2 14.1Q17.5 14 18.1 14Q18.2 14 18.4 14.1ZM2.7 18Q2.5 18.1 2.3 18.3Q2.1 18.4 2 18.6Q1.9 19 2.1 19.4Q2.2 19.8 2.6 19.9L2.8 20L9.9 20Q10.8 20 11.1 20Q11.3 20 11.4 19.9Q11.6 19.8 11.8 19.7Q11.8 19.6 11.9 19.4Q12.1 19 11.9 18.6Q11.8 18.3 11.4 18.1L11.2 18L7 18Q2.9 18 2.7 18Z",
  "Play next": "M4.6 3Q3.9 3.1 3.2 3.6Q2.6 4 2.3 4.7Q2.1 5.1 2 5.5Q2 5.7 2 12Q2 18.3 2 18.5Q2.1 19.1 2.5 19.7Q2.6 19.9 2.9 20.2Q3.2 20.4 3.4 20.6Q4.1 20.9 4.8 21Q5.5 21 6.2 20.8Q6.3 20.7 11.3 17.7Q16.4 14.7 16.7 14.5Q17.4 14 17.7 13.2Q18.1 12.3 17.9 11.5Q17.8 10.9 17.5 10.4Q17.2 9.9 16.8 9.6Q16.6 9.5 11.5 6.4Q6.3 3.3 6.1 3.2Q5.8 3.1 5.6 3.1Q5.4 3 5.1 3Q4.8 3 4.6 3ZM20.7 3Q20.5 3.1 20.3 3.3Q20.1 3.4 20 3.6L20 3.8V20.2L20 20.4Q20.2 20.7 20.6 20.9Q20.7 21 21 21Q21.2 21 21.4 20.9Q21.8 20.7 21.9 20.4L22 20.2V3.8L21.9 3.6Q21.8 3.3 21.4 3.1Q21.1 3 20.7 3ZM5.3 5.1Q5.5 5.1 10.5 8.2Q15.6 11.2 15.7 11.3Q15.8 11.4 15.9 11.6Q15.9 11.7 15.9 11.7Q16 11.8 16 12Q16 12.2 15.9 12.3Q15.9 12.3 15.9 12.4Q15.8 12.6 15.7 12.7Q15.6 12.8 10.5 15.8Q5.5 18.9 5.3 18.9Q5.2 19 5 19Q4.4 19 4.1 18.4L4 18.2V5.8L4.1 5.6Q4.3 5.2 4.7 5.1Q4.8 5 5 5Q5.2 5 5.3 5.1Z",
  "Remove from playlist": "M2.8 4Q2.5 4.1 2.3 4.3Q1.9 4.7 2 5.2Q2.1 5.7 2.5 5.9L2.7 6H16.2L16.4 5.9Q16.5 5.8 16.8 5.7Q16.9 5.6 16.9 5.5Q16.9 5.4 16.9 5.2Q17 4.8 16.9 4.5Q16.8 4.2 16.4 4.1L16.2 4H9.6Q3 4 2.8 4ZM2.7 11Q2.5 11.1 2.3 11.2Q2.2 11.4 2.1 11.6Q2 11.7 2 12Q2 12.3 2.1 12.4Q2.1 12.6 2.3 12.7Q2.4 12.8 2.5 12.9L2.7 13H11.2L11.3 12.9Q11.8 12.8 11.9 12.4Q12 12.3 12 12Q12 11.8 11.9 11.8Q11.9 11.7 11.9 11.6Q11.8 11.4 11.8 11.3Q11.5 11.1 11.4 11.1Q11.2 11 10.8 11H7Q2.8 11 2.7 11ZM14.8 11Q14.5 11.1 14.3 11.2Q14.2 11.4 14.1 11.6Q14 11.7 14 12Q14 12.3 14.1 12.4Q14.1 12.6 14.3 12.7Q14.4 12.8 14.5 12.9L14.8 13H21.3L21.4 12.9Q21.6 12.8 21.8 12.7Q21.8 12.6 21.9 12.4Q22.1 12.3 22.1 12Q22.1 11.7 21.9 11.6Q21.8 11.3 21.4 11.1L21.3 11H18.1Q14.8 11 14.8 11ZM2.7 18Q2.5 18.1 2.3 18.3Q2.1 18.4 2 18.6Q1.9 19 2.1 19.4Q2.2 19.8 2.6 19.9L2.8 20H9.4Q16 20 16.2 20Q16.6 19.9 16.9 19.6Q17 19.2 16.9 18.8Q16.9 18.6 16.9 18.5Q16.9 18.4 16.8 18.3Q16.5 18.2 16.4 18.1L16.2 18L9.6 18Q2.9 18 2.7 18Z",
  "Remove from queue": "M2.8 4Q2.5 4.1 2.3 4.3Q1.9 4.7 2 5.2Q2.1 5.7 2.5 5.9L2.7 6H16.2L16.4 5.9Q16.5 5.8 16.8 5.7Q16.9 5.6 16.9 5.5Q16.9 5.4 16.9 5.2Q17 4.8 16.9 4.5Q16.8 4.2 16.4 4.1L16.2 4H9.6Q3 4 2.8 4ZM2.7 11Q2.5 11.1 2.3 11.2Q2.2 11.4 2.1 11.6Q2 11.7 2 12Q2 12.3 2.1 12.4Q2.1 12.6 2.3 12.7Q2.4 12.8 2.5 12.9L2.7 13H11.2L11.3 12.9Q11.8 12.8 11.9 12.4Q12 12.3 12 12Q12 11.8 11.9 11.8Q11.9 11.7 11.9 11.6Q11.8 11.4 11.8 11.3Q11.5 11.1 11.4 11.1Q11.2 11 10.8 11H7Q2.8 11 2.7 11ZM14.8 11Q14.5 11.1 14.3 11.2Q14.2 11.4 14.1 11.6Q14 11.7 14 12Q14 12.3 14.1 12.4Q14.1 12.6 14.3 12.7Q14.4 12.8 14.5 12.9L14.8 13H21.3L21.4 12.9Q21.6 12.8 21.8 12.7Q21.8 12.6 21.9 12.4Q22.1 12.3 22.1 12Q22.1 11.7 21.9 11.6Q21.8 11.3 21.4 11.1L21.3 11H18.1Q14.8 11 14.8 11ZM2.7 18Q2.5 18.1 2.3 18.3Q2.1 18.4 2 18.6Q1.9 19 2.1 19.4Q2.2 19.8 2.6 19.9L2.8 20H9.4Q16 20 16.2 20Q16.6 19.9 16.9 19.6Q17 19.2 16.9 18.8Q16.9 18.6 16.9 18.5Q16.9 18.4 16.8 18.3Q16.5 18.2 16.4 18.1L16.2 18L9.6 18Q2.9 18 2.7 18Z",
  "Pin to Listen again": "M7.7 1Q7.2 1.1 6.7 1.3Q6.1 1.6 5.7 2.1Q5.3 2.6 5.1 3.2Q5.1 3.4 5 3.5Q5 3.6 5 4Q5 4.4 5 4.6Q5.1 4.8 5.2 5.2Q5.5 5.9 6.2 6.4Q6.9 6.9 7.7 7L8 7V8.9Q8 10.7 8 10.9Q7.9 11.1 7.9 11.2Q7.8 11.4 7.6 11.6Q7.3 11.7 6.5 12.1Q5.4 12.7 5.2 12.8Q4.8 13.2 4.5 13.6Q4.2 14 4.1 14.6Q4 14.8 4 14.9Q4 15.1 4 15.6Q4 16.2 4 16.3Q4 16.4 4.1 16.6Q4.2 17 4.5 17.3Q4.8 17.6 5.1 17.8L5.1 17.8Q5.3 17.9 5.5 18Q5.7 18 6.3 18H11V21.9Q11 22.2 11.1 22.4Q11.1 22.5 11.3 22.7Q11.4 22.8 11.6 22.9Q11.8 23 12 23Q12.2 23 12.4 22.9Q12.6 22.8 12.7 22.7Q12.9 22.5 12.9 22.4Q13 22.2 13 21.9V18H17.7Q18.3 18 18.5 18Q18.6 17.9 18.9 17.8L18.9 17.8Q19.2 17.6 19.5 17.3Q19.8 17 19.9 16.6Q20 16.4 20 16.3Q20 16.2 20 15.6Q20 15.1 20 14.9Q20 14.8 19.9 14.6Q19.8 14 19.5 13.6Q19.2 13.2 18.8 12.8Q18.6 12.7 17.5 12.1Q16.6 11.7 16.4 11.6Q16.2 11.4 16.1 11.2Q16 11.1 16 10.9Q16 10.7 16 8.9V7L16.3 7Q17.1 6.9 17.8 6.4Q18.4 5.9 18.8 5.2Q18.9 4.8 18.9 4.6Q19 4.4 19 4Q19 3.6 18.9 3.5Q18.9 3.4 18.9 3.2Q18.7 2.6 18.3 2.1Q17.9 1.6 17.3 1.3Q16.8 1.1 16.2 1Q15.9 1 12 1Q8 1 7.7 1ZM16.4 3.1Q17 3.4 17 4Q17 4.5 16.7 4.7Q16.4 5 15.9 5Q15.7 5 15.5 5.1Q15.2 5.1 15 5.2Q14.8 5.4 14.6 5.6Q14.3 5.8 14.2 6.1L14.2 6.1Q14.1 6.4 14.1 6.5Q14 6.7 14 7.2V11.3L14.1 11.6Q14.4 12.6 15.3 13.2Q15.5 13.3 16.5 13.9Q17.6 14.4 17.7 14.5Q17.8 14.6 17.9 14.8Q17.9 14.9 18 15Q18 15.1 18 15.5V16H6V15.5Q6 15.1 6 15Q6 14.9 6.1 14.8Q6.2 14.6 6.3 14.5Q6.4 14.4 7.5 13.9Q8.5 13.3 8.7 13.2Q9.5 12.6 9.9 11.6L10 11.3V7.2Q10 6.7 9.9 6.5Q9.9 6.4 9.8 6.1L9.8 6.1Q9.6 5.8 9.4 5.6Q9.2 5.4 8.9 5.2Q8.8 5.1 8.5 5.1Q8.3 5 8.1 5Q7.4 5 7.1 4.5Q6.9 4 7.1 3.6Q7.3 3.1 7.7 3Q7.9 3 12 3L16.2 3Z",
  "Unpin from Listen again": "M1.9 1Q1.4 1.1 1.1 1.5Q0.9 2 1.1 2.5Q1.2 2.6 4.6 6L8 9.4V10.1Q8 10.6 8 10.8Q8 11.1 7.9 11.2Q7.8 11.4 7.6 11.6Q7.4 11.7 6.5 12.1Q5.4 12.7 5.2 12.8Q4.8 13.2 4.5 13.6Q4.2 14 4.1 14.6Q4 14.8 4 14.9Q4 15.1 4 15.6Q4 16.2 4 16.3Q4 16.4 4.1 16.6Q4.2 17 4.5 17.3Q4.8 17.6 5.1 17.8L5.1 17.8Q5.4 17.9 5.5 18Q5.7 18 6.3 18H11V21.9Q11 22.2 11.1 22.4Q11.1 22.5 11.3 22.7Q11.4 22.8 11.6 22.9Q11.8 23 12 23Q12.2 23 12.4 22.9Q12.6 22.8 12.7 22.7Q12.9 22.5 12.9 22.4Q13 22.2 13 21.9V18H16.6L19 20.4Q21.4 22.8 21.5 22.9Q22 23.1 22.5 22.9Q22.9 22.7 23 22.2Q23.1 21.8 22.9 21.5Q22.8 21.4 12.8 11.4Q2.8 1.4 2.6 1.2Q2.3 1 1.9 1ZM7.7 1Q7.4 1.1 7.2 1.3Q6.8 1.7 6.9 2.2Q7 2.7 7.5 2.9L7.6 3L16.3 3L16.4 3.1Q17 3.4 17 4Q17 4.5 16.7 4.7Q16.4 5 15.9 5Q15.7 5 15.5 5.1Q15.3 5.1 15.1 5.2Q14.8 5.4 14.6 5.6Q14.4 5.8 14.2 6.1Q14.1 6.4 14.1 6.7Q14 6.9 14 8.1V9.4Q14 9.6 14.1 9.7Q14.1 9.9 14.3 10Q14.4 10.2 14.6 10.3Q14.8 10.3 15 10.3Q15.2 10.3 15.4 10.3Q15.6 10.2 15.7 10Q15.9 9.9 15.9 9.7Q16 9.6 16 9.4Q16 9.2 16 8.3V7L16.3 7Q17.1 6.9 17.8 6.4Q18.5 5.9 18.8 5.2Q18.9 4.8 19 4.6Q19 4.4 19 4Q19 3.6 19 3.5Q18.9 3.4 18.9 3.2Q18.7 2.6 18.3 2.1Q17.9 1.6 17.3 1.3Q16.8 1.1 16.3 1Q15.9 1 11.9 1Q7.9 1 7.7 1ZM12.3 13.7 14.6 16H6V15.5Q6 15.1 6 15Q6.1 14.9 6.1 14.8Q6.2 14.6 6.3 14.5Q6.4 14.4 7.5 13.9Q8.5 13.3 8.7 13.2Q9.1 13 9.4 12.5Q9.8 12.1 9.9 11.6L9.9 11.4Z",
  "Copy link": "M16.1 1.2Q15.2 1.3 14.4 1.7Q13.8 1.9 13.2 2.3Q13 2.5 12 3.6Q10.9 4.6 10.9 4.7Q10.7 5 10.8 5.4Q10.8 5.7 11.1 5.9Q11.2 6.1 11.6 6.2Q12 6.2 12.2 6Q12.4 6 13.4 5Q14.4 4 14.6 3.8Q15.5 3.2 16.6 3.1Q17.8 3 18.8 3.5Q19.8 4.1 20.4 5.1Q20.9 5.9 20.9 6.9Q20.9 7.9 20.6 8.8Q20.4 9.1 20.2 9.3Q20.1 9.5 19.7 9.9Q19.4 10.2 18.4 11.3Q16.6 13 16.4 13.2Q15.8 13.7 15.1 13.9Q14.2 14.1 13.6 14Q12 13.8 10.9 12.5Q10.7 12.3 10.6 12.2Q10.5 12.1 10.2 12Q9.9 11.9 9.5 12.1Q9.2 12.3 9.1 12.7Q9 13 9.1 13.2Q9.1 13.5 9.2 13.8Q10.4 15.1 12.1 15.7Q13.8 16.2 15.5 15.8Q16.6 15.5 17.8 14.7Q17.9 14.5 19.7 12.8Q21.4 11.1 21.6 10.8Q22.6 9.6 22.9 8Q22.9 7.7 22.9 7.1Q22.9 6.5 22.9 6.2Q22.6 4.2 21.2 2.8Q20.4 2.1 19.6 1.7Q18.7 1.2 17.8 1.1Q17.4 1.1 16.9 1.1Q16.4 1.1 16.1 1.2ZM9.2 8.1Q7.6 8.3 6.3 9.3Q6.1 9.5 4.4 11.1Q2.7 12.8 2.5 13.1Q1.6 14.1 1.3 15.4Q1.2 15.9 1.1 16.2Q1.1 16.5 1.1 16.9Q1.1 17.4 1.1 17.7Q1.1 18 1.3 18.4Q1.6 19.7 2.4 20.7Q3.3 21.7 4.4 22.3Q5.7 22.9 7.1 22.9Q8.5 22.9 9.7 22.3Q10.2 22 10.7 21.7Q11.1 21.4 12 20.4Q12.8 19.7 13 19.5Q13.1 19.3 13.2 19.2Q13.2 18.8 13.2 18.5Q13.1 18.1 12.7 17.9Q12.5 17.8 12.2 17.8H12.2Q12 17.8 11.9 17.9Q11.8 17.9 11.5 18.1Q11.4 18.3 10.8 18.9L10.7 19Q9.7 20 9.5 20.1Q8.9 20.6 8.2 20.8Q7.4 21 6.7 20.9Q5.7 20.8 4.9 20.3Q4.1 19.8 3.6 19Q3.1 18.1 3.1 17.1Q3 16.1 3.5 15.2Q3.6 14.9 3.7 14.7Q3.9 14.5 4.3 14.1Q4.6 13.8 5.6 12.7Q7.4 11 7.6 10.8Q8.5 10.1 9.7 10Q10.7 9.9 11.6 10.3Q12.5 10.7 13.1 11.5Q13.2 11.7 13.4 11.8Q13.6 11.9 13.7 12Q14 12 14.2 12Q14.5 11.9 14.7 11.7Q14.9 11.5 15 11.2Q15 10.9 14.9 10.6Q14.9 10.5 14.6 10.2Q14.4 9.9 14.2 9.7Q13.5 9 12.6 8.6Q11.7 8.2 10.7 8Q10.5 8 10 8Q9.4 8 9.2 8.1Z",
  "Start radio": "M4.7 4Q4.5 4 4.3 4.2Q4.1 4.3 3.8 4.7Q1.5 7.3 1 10.8Q1 11.3 1 12Q1 12.7 1 13.2Q1.4 16.4 3.4 18.8Q3.6 19.1 3.9 19.5Q4.2 19.8 4.3 19.9Q4.5 20 4.6 20Q4.8 20.1 5 20.1Q5.4 20 5.6 19.7Q5.9 19.5 5.9 19.1Q5.9 18.8 5.8 18.7Q5.7 18.5 5.4 18.1Q4.6 17.2 4 16.2Q3 14.2 3 12Q3 9.8 4 7.8Q4.6 6.8 5.4 5.9Q5.7 5.5 5.8 5.3Q5.9 5.2 5.9 4.9Q5.9 4.6 5.7 4.3Q5.5 4 5.1 4Q4.9 3.9 4.7 4ZM18.8 4Q18.4 4.1 18.2 4.4Q18 4.7 18.1 5.1Q18.1 5.3 18.2 5.4Q18.3 5.6 18.6 5.9Q19.4 6.8 20 7.8Q21 9.8 21 12Q21 14.2 20 16.2Q19.4 17.2 18.6 18.1Q18.3 18.4 18.2 18.6Q18.1 18.7 18.1 18.9Q18 19.3 18.2 19.6Q18.4 19.8 18.7 20Q19 20.1 19.3 20Q19.5 20 19.7 19.8Q19.8 19.7 20.1 19.4Q22.5 16.8 22.9 13.2Q23 12.8 23 12Q23 11.3 22.9 10.8Q22.6 8 21.1 5.8Q20.8 5.4 20.4 4.9Q20 4.5 19.8 4.2Q19.6 4.1 19.3 4Q19 3.9 18.8 4ZM7.6 6.8Q7.3 6.8 6.9 7.2Q5.6 8.5 5.2 10.4Q5 11.2 5 12Q5 12.8 5.2 13.6Q5.5 15 6.4 16.2Q6.6 16.5 6.9 16.8Q7.2 17.1 7.3 17.1Q7.7 17.4 8.2 17.1Q8.6 16.9 8.7 16.4Q8.8 16.2 8.7 15.9Q8.6 15.7 8.4 15.4Q7.7 14.7 7.3 13.8Q7 13 7 12Q7 11 7.3 10.2Q7.7 9.3 8.4 8.6Q8.6 8.3 8.7 8.1Q8.8 7.8 8.7 7.6Q8.7 7.4 8.6 7.3Q8.6 7.2 8.5 7.1Q8.1 6.7 7.6 6.8ZM16.1 6.8Q15.8 6.8 15.5 7.1Q15.4 7.2 15.4 7.3Q15.3 7.4 15.3 7.6Q15.2 7.8 15.3 8.1Q15.4 8.3 15.6 8.6Q16.9 9.9 17 11.6Q17.1 13.8 15.6 15.4Q15.4 15.7 15.3 15.9Q15.2 16.2 15.3 16.4Q15.4 16.9 15.8 17.1Q16.2 17.4 16.7 17.1Q16.8 17.1 17.1 16.8Q17.8 16 18.3 15Q18.8 14 18.9 12.9Q19 12.3 19 11.7Q19 11 18.8 10.4Q18.5 9 17.6 7.8Q17.4 7.5 17.1 7.2Q16.8 6.9 16.7 6.9Q16.4 6.7 16.1 6.8ZM11.5 9Q10.9 9.1 10.3 9.5Q9.8 9.9 9.4 10.4Q9 11.2 9 12.1Q9 13 9.5 13.7Q10 14.4 10.9 14.8Q11.6 15.1 12.4 15Q13.2 14.9 13.8 14.4Q14.5 13.9 14.8 13.1Q15 12.6 15 12Q15 11.4 14.8 10.9Q14.5 10.2 13.9 9.7Q13.2 9.2 12.4 9Q12 9 11.5 9ZM12.4 11.1Q12.7 11.3 12.9 11.6Q12.9 11.7 13 11.7Q13 11.8 13 12Q13 12.2 13 12.3Q12.9 12.3 12.9 12.4Q12.7 12.7 12.4 12.9Q12.3 13 12 13Q11.7 13 11.6 12.9Q11.3 12.7 11.1 12.4Q11.1 12.3 11 12.3Q11 12.2 11 12Q11 11.8 11 11.7Q11.1 11.7 11.1 11.6Q11.3 11.2 11.7 11Q11.8 11 12 11Q12.3 11 12.4 11.1Z",
  "Add to playlist": "M2.8 4Q2.5 4.1 2.3 4.3Q1.9 4.7 2 5.2Q2.1 5.7 2.5 5.9L2.7 6H16.2L16.4 5.9Q16.5 5.8 16.8 5.7Q16.9 5.6 16.9 5.5Q16.9 5.4 16.9 5.2Q17 4.8 16.9 4.5Q16.8 4.2 16.4 4.1L16.2 4H9.6Q3 4 2.8 4ZM17.8 8Q17.4 8.2 17.1 8.6Q17 8.7 17 8.8Q17 9 17 9.9V11H14.8L14.5 11.1Q14.2 11.3 14.1 11.6Q14 11.7 14 12Q14 12.3 14.1 12.4Q14.1 12.6 14.3 12.7Q14.4 12.8 14.5 12.9Q14.8 13 14.8 13Q15 13 15.8 13H17V14.1Q17 15 17 15.2Q17 15.3 17.1 15.4Q17.1 15.6 17.4 15.7Q17.4 15.8 17.6 15.9Q17.8 16 18.1 16Q18.3 16 18.4 15.9Q18.6 15.8 18.8 15.7Q18.8 15.6 18.9 15.4Q18.9 15.3 19.1 15.2Q19.1 15 19.1 14.1V13H20.1Q21.1 13 21.1 13Q21.3 13 21.4 12.9Q21.6 12.8 21.8 12.7Q21.8 12.6 21.9 12.4Q22.1 12.3 22.1 12Q22.1 11.7 21.9 11.6Q21.8 11.3 21.4 11.1L21.3 11H19.1V9.9Q19.1 9 19.1 8.8Q18.9 8.7 18.9 8.6Q18.8 8.3 18.4 8.1Q18.3 8 18.1 8Q17.9 8 17.8 8ZM2.7 11Q2.5 11.1 2.3 11.2Q2.2 11.4 2.1 11.6Q2 11.7 2 12Q2 12.3 2.1 12.4Q2.1 12.6 2.3 12.7Q2.4 12.8 2.5 12.9L2.7 13H11.2L11.3 12.9Q11.8 12.8 11.9 12.4Q12 12.3 12 12Q12 11.8 11.9 11.8Q11.9 11.7 11.9 11.6Q11.8 11.4 11.8 11.3Q11.5 11.1 11.4 11.1Q11.2 11 10.8 11H7Q2.8 11 2.7 11ZM2.7 18Q2.5 18.1 2.3 18.3Q2.1 18.4 2 18.6Q1.9 19 2.1 19.4Q2.2 19.8 2.6 19.9L2.8 20H9.4Q16 20 16.2 20Q16.6 19.9 16.9 19.6Q17 19.2 16.9 18.8Q16.9 18.6 16.9 18.5Q16.9 18.4 16.8 18.3Q16.5 18.2 16.4 18.1L16.2 18L9.6 18Q2.9 18 2.7 18Z",
  get "Remove like"() { return this["Like song"]; },
  "Like song": "M19 14c1.5-1.5 3-3.2 3-5.5A5.5 5.5 0 0 0 16.5 3c-1.8 0-3 .5-4.5 2-1.5-1.5-2.7-2-4.5-2A5.5 5.5 0 0 0 2 8.5c0 2.3 1.5 4 3 5.5l7 7z",
  "Dislike song": "M17 14V2M9 18.12 10 14H4.17a2 2 0 0 1-1.92-2.56l2.33-8A2 2 0 0 1 6.5 2H20a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2h-2.76a2 2 0 0 0-1.79 1.11L12 22a3.13 3.13 0 0 1-3-3.88z",
  "Download": "M11.7 2Q11.3 2.2 11.1 2.6L11 2.7V12.6L9.3 10.9Q8.2 9.8 7.9 9.5Q7.5 9.1 7.4 9.1Q7.1 9 6.7 9Q6.4 9.1 6.2 9.4Q6 9.7 6 10.1V10.1Q6 10.3 6.1 10.4Q6.2 10.6 6.7 11.2L8.8 13.2Q11.4 15.8 11.5 15.9Q11.6 16 11.7 16Q11.8 16 12 16Q12.2 16 12.3 16Q12.3 16 12.4 15.9Q12.6 15.8 15.2 13.2Q17 11.4 17.4 11Q17.8 10.5 17.9 10.4Q18.1 10 17.9 9.6Q17.8 9.3 17.4 9.1Q17.2 9 17 9H16.9Q16.7 9 16.6 9.1Q16.4 9.2 16.1 9.5Q15.8 9.8 14.9 10.7L13 12.6V2.7L12.9 2.6Q12.7 2.3 12.4 2.1Q12.3 2 12 2Q11.8 2 11.7 2ZM2.7 14Q2.3 14.2 2.1 14.6L2 14.7L2 19.2Q2 19.6 2.1 19.7Q2.3 20.5 2.9 21.1Q3.4 21.7 4.3 21.9Q4.4 22 5.5 22L12 22L18.5 22Q19.5 22 19.7 21.9Q20.5 21.7 21.1 21.1Q21.7 20.5 21.9 19.7Q21.9 19.6 21.9 19.2L22 14.7L21.9 14.6Q21.7 14.3 21.4 14.1Q21.3 14.1 21.2 14Q21.2 14 21 14Q20.8 14 20.7 14Q20.6 14.1 20.6 14.1Q20.2 14.3 20.1 14.6L20 14.7L20 19.2L19.9 19.4Q19.7 19.9 19.2 20Q19 20 12 20Q5 20 4.8 20Q4.3 19.9 4.1 19.4L4 19.2L4 14.7L3.9 14.6Q3.7 14.3 3.4 14.1Q3.3 14 3 14Q2.8 14 2.7 14Z",
  "Delete from downloads folder": "M9.7 1Q8.9 1.1 8.2 1.6Q7.5 2.1 7.2 2.8Q7.1 3.1 7 3.4Q7 3.7 7 4.3L7 5H2.7L2.6 5.1Q2.2 5.3 2.1 5.6Q2 5.7 2 6Q2 6.3 2.1 6.4Q2.1 6.6 2.3 6.7Q2.4 6.8 2.5 6.9Q2.6 7 2.8 7Q2.9 7 3.3 7H4L4 20.4L4.1 20.7Q4.2 21.1 4.4 21.5Q4.6 21.8 4.9 22.1Q5.2 22.4 5.5 22.6Q5.8 22.8 6.3 22.9L6.6 23H17.4L17.7 22.9Q18.1 22.8 18.5 22.6Q18.8 22.4 19.1 22.1Q19.4 21.8 19.6 21.5Q19.8 21.1 19.9 20.7L20 20.4L20 7H20.6Q21.1 7 21.2 7Q21.3 7 21.4 6.9Q21.5 6.8 21.7 6.7Q21.8 6.6 21.9 6.4Q22 6.3 22 6Q22 5.7 21.9 5.6Q21.7 5.3 21.4 5.1L21.3 5H17L17 4.3Q17 3.8 17 3.6Q17 3.5 16.9 3.3Q16.6 2.3 15.9 1.7Q15.2 1.1 14.2 1Q13.9 1 12 1Q10 1 9.7 1ZM14.4 3.1Q14.7 3.3 14.9 3.6Q14.9 3.7 14.9 3.8Q15 3.9 15 4.4V5H9V4.4Q9 3.9 9 3.8Q9 3.7 9.1 3.6Q9.2 3.3 9.5 3.2V3.1Q9.6 3.1 9.8 3Q9.9 3 10.4 3L14.2 3ZM18 13.6 18 20.2 17.9 20.4Q17.7 20.8 17.3 21Q17.1 21 12 21Q6.8 21 6.7 21Q6.3 20.8 6.1 20.4L6 20.2L6 7H18ZM9.8 10Q9.6 10.1 9.4 10.2Q9.2 10.4 9.1 10.6L9 10.8L9 16.5Q9 17.1 9 17.3Q9.1 17.4 9.2 17.5L9.2 17.6Q9.4 18 9.9 18Q10.4 18 10.7 17.7Q10.9 17.5 11 17.2Q11 17 11 14Q11 11 11 10.8Q10.9 10.4 10.6 10.2Q10.2 10 9.8 10ZM13.8 10Q13.5 10.1 13.3 10.3Q13.1 10.5 13 10.8Q13 11 13 14Q13 17 13 17.2Q13.1 17.5 13.3 17.7Q13.6 18 14.1 18Q14.5 18 14.8 17.6L14.8 17.5Q14.9 17.4 14.9 17.3Q15 17.1 15 16.5V10.8L14.9 10.7Q14.8 10.3 14.5 10.1Q14.2 10 13.8 10Z",
  "Go to artist": "M11.3 2.1Q9.9 2.3 8.8 3.1Q7.8 4 7.3 5.3Q7 6.1 7 7Q7 7.5 7.1 7.9Q7.1 8.3 7.3 8.7Q7.6 9.5 8.1 10.2Q8.7 10.8 9.4 11.3Q10 11.6 10.6 11.8Q11.2 12 12 12Q12.4 12 12.6 12Q12.9 11.9 13.2 11.9Q14.2 11.6 15.1 10.9Q16 10.2 16.5 9.2Q16.8 8.5 16.9 7.7Q17 7.5 17 7Q17 6.6 16.9 6.3Q16.8 5.2 16.1 4.2Q15.5 3.3 14.5 2.7Q13.8 2.3 12.9 2.1Q12.6 2 12.1 2Q11.6 2 11.3 2.1ZM12.3 4Q13 4.1 13.7 4.5Q14.3 5 14.7 5.7Q15 6.3 15 7.2Q14.9 8 14.5 8.6Q14.2 9 13.8 9.3Q13.5 9.6 13 9.8Q12.7 9.9 12.6 9.9Q12.4 10 12 10Q11.6 10 11.4 9.9Q11.3 9.9 10.9 9.8Q10.3 9.6 9.8 9Q9.3 8.4 9.1 7.8Q8.9 7 9.1 6.2Q9.3 5.4 9.9 4.9Q10.5 4.3 11.2 4.1Q11.4 4.1 11.7 4Q11.9 4 12 4ZM8.3 14.1Q6.6 14.3 5.5 15.5Q4.5 16.4 4.2 17.7Q4 18.1 4 18.5Q4 18.8 4 19.9V21.2L4.1 21.4Q4.2 21.6 4.3 21.7Q4.7 22.1 5.2 22Q5.7 21.9 5.9 21.4L6 21.3L6 19.9Q6 18.8 6 18.6Q6.1 18.3 6.2 18Q6.4 17.3 7 16.8Q7.5 16.3 8.2 16.1Q8.5 16 9.1 16Q9.8 16 12 16Q14.2 16 14.8 16Q15.5 16 15.8 16.1Q16.5 16.3 17.1 16.8Q17.6 17.4 17.8 18.1Q17.9 18.4 18 18.6Q18 18.9 18 19.9L18 21.3L18.1 21.4Q18.3 21.9 18.8 22Q19.3 22.1 19.7 21.7Q19.8 21.6 19.9 21.4L20 21.2V19.9Q20 18.8 20 18.5Q19.9 18.1 19.8 17.7Q19.7 17.2 19.4 16.7Q19 15.8 18.1 15.1Q17.3 14.5 16.4 14.2L16.3 14.2Q16 14.1 15.8 14.1Q15.5 14 14.8 14L12.1 14Q8.6 14 8.3 14.1Z",
  "Go to album": "M11.4 1Q9.4 1.1 7.5 1.9Q5.7 2.7 4.3 4.1Q2.8 5.4 2 7.2Q1.1 9 0.9 10.9Q0.9 11.3 0.9 12Q0.9 12.7 0.9 13.1Q1.1 15 2 16.8Q3.1 19.2 5.2 20.8Q7.4 22.4 9.9 22.8Q10.9 23 11.9 23Q13.2 23 14.4 22.7Q15.5 22.5 16.8 21.9Q18.8 20.9 20.4 19Q21.9 17.1 22.6 14.8Q23.1 12.9 22.8 10.9Q22.6 9 21.8 7.2Q20.8 5.2 19.1 3.6Q17.3 2.1 15.1 1.5Q13.3 0.9 11.4 1ZM13 3.1Q14.9 3.3 16.4 4.2Q18.1 5.2 19.1 6.6Q20.6 8.5 20.8 11Q20.9 11.3 20.9 12Q20.9 12.7 20.8 13Q20.6 15 19.6 16.6Q18.6 18.3 17.1 19.4Q16.2 20 15.2 20.4Q14.2 20.8 13.1 20.9Q12.8 21 11.9 21Q11.1 21 10.6 20.9Q8.8 20.6 7.3 19.7Q5.8 18.8 4.7 17.4Q3.3 15.5 2.9 13Q2.9 12.7 2.9 12Q2.9 11.3 2.9 11Q3.2 9.1 4.1 7.5Q5 5.9 6.5 4.8Q7.5 4.1 8.6 3.6Q9.8 3.2 10.9 3.1L11.3 3Q11.5 3 12.1 3Q12.8 3 13 3.1ZM7.4 6.8Q7 7 6.4 7.7Q5.7 8.5 5.3 9.7Q4.9 10.8 4.9 11.9Q4.9 12.2 5 12.4Q5 12.5 5.2 12.7Q5.4 12.9 5.5 12.9Q5.7 13 5.9 13Q6.2 13 6.3 12.9Q6.4 12.8 6.6 12.7Q6.7 12.6 6.8 12.4Q6.9 12.2 6.9 11.7Q6.9 11.3 7.1 10.8Q7.2 10.2 7.4 9.8Q7.7 9.3 8.2 8.7Q8.5 8.4 8.6 8.2Q8.8 8.1 8.8 7.8Q8.8 7.5 8.6 7.4Q8.6 7.3 8.4 7.1Q8.2 7 8.1 6.9Q8 6.8 7.7 6.8Q7.5 6.8 7.4 6.8ZM11.4 9Q10.8 9.1 10.2 9.5Q9.8 9.9 9.3 10.4Q8.9 11.2 8.9 12.1Q8.9 13 9.4 13.7Q9.9 14.4 10.8 14.8Q11.5 15.1 12.3 15Q13.1 14.9 13.8 14.4Q14.4 13.9 14.8 13.1Q14.9 12.6 14.9 12Q14.9 11.4 14.8 10.9Q14.4 10.2 13.8 9.7Q13.1 9.2 12.3 9Q11.9 9 11.4 9ZM12.3 11.1Q12.6 11.3 12.8 11.6Q12.8 11.7 12.9 11.7Q12.9 11.8 12.9 12Q12.9 12.2 12.9 12.3Q12.8 12.3 12.8 12.4Q12.6 12.7 12.3 12.9Q12.2 13 11.9 13Q11.6 13 11.5 12.9Q11.2 12.7 11 12.4Q11 12.3 10.9 12.3Q10.9 12.2 10.9 12Q10.9 11.8 10.9 11.7Q11 11.7 11 11.6Q11.2 11.2 11.6 11Q11.8 11 11.9 11Q12.2 11 12.3 11.1ZM17.6 11Q17.4 11.1 17.3 11.3Q17.1 11.4 17.1 11.6Q16.9 11.8 16.9 12.3Q16.9 12.6 16.9 13Q16.8 13.4 16.5 13.8Q16.4 14.5 15.6 15.3Q15.3 15.6 15.2 15.8Q15.1 15.9 15.1 16.2Q15.1 16.5 15.2 16.6Q15.2 16.8 15.4 16.9Q15.6 17.1 15.8 17.1Q15.8 17.2 16.1 17.2Q16.4 17.2 16.5 17.1Q16.6 17 16.9 16.8Q17.6 16.3 18.1 15.4Q18.6 14.6 18.8 13.7Q18.8 13.3 18.8 13Q18.9 12.7 18.9 12.3Q18.9 11.9 18.9 11.8Q18.9 11.7 18.8 11.6Q18.6 11.3 18.3 11.1Q18.2 11 17.9 11Q17.8 11 17.6 11Z",
  "Play": "M5.4 2.1Q4.5 2.2 3.9 2.9Q3.2 3.6 3 4.5Q3 4.7 3 12Q3 19.3 3 19.5Q3.2 20.4 3.9 21.1Q4.8 22 6.1 22Q6.5 22 6.7 21.9Q7 21.8 7.2 21.7Q7.5 21.6 13.4 18.2Q19.3 14.7 19.6 14.5Q20 14.2 20.4 13.8Q20.7 13.4 20.8 13Q21 12.5 21 12Q21 11.5 20.8 11Q20.5 10.1 19.7 9.6Q19.5 9.4 13.5 5.9Q7.6 2.4 7.3 2.3Q6.9 2.1 6.4 2Q5.9 2 5.4 2.1ZM6.4 4.1Q6.6 4.2 12.6 7.7Q18.6 11.2 18.7 11.3Q18.8 11.4 18.9 11.6Q18.9 11.7 19 11.8Q19 11.9 19 12Q19 12.1 19 12.2Q18.9 12.3 18.9 12.4Q18.8 12.6 18.7 12.7Q18.6 12.8 12.5 16.4Q6.4 19.9 6.2 20Q6 20 5.9 20Q5.3 19.9 5.1 19.4L5 19.2V4.8L5.1 4.6Q5.3 4.2 5.6 4.1Q6 3.9 6.4 4.1Z",
  "Shuffle": "M17.8 1Q17.5 1.1 17.3 1.3Q17.1 1.5 17 1.8Q17 2.1 17.1 2.4Q17.1 2.5 17.3 2.7Q17.5 2.9 18.4 3.7Q19.6 5 19.6 5Q19.6 5 17.4 5Q15.9 5 15.6 5Q15.2 5 15 5.1Q14.1 5.3 13.3 5.8Q12.5 6.3 12 7.1Q11.8 7.2 9.2 11.4Q6.6 15.6 6.4 15.7Q5.8 16.7 4.6 16.9Q4.4 17 3.1 17H1.7L1.6 17.1Q1.2 17.3 1.1 17.7Q0.9 18 1.1 18.4Q1.2 18.6 1.3 18.7Q1.5 18.9 1.6 18.9Q1.8 19 2 19Q2.2 19 3.1 19Q4 19 4.3 19Q4.6 19 4.8 18.9Q6.5 18.6 7.6 17.5Q7.8 17.2 8 17Q8.2 16.8 10.8 12.6L13.6 8.3Q13.9 7.8 14.4 7.5Q14.8 7.2 15.4 7.1Q15.6 7 17.6 7Q19.6 7 19.6 7Q19.6 7 18.4 8.3Q17.5 9.1 17.3 9.3Q17.1 9.5 17.1 9.6Q17 9.9 17 10.2Q17.1 10.5 17.3 10.7Q17.6 11 18 11H18Q18.3 11 18.4 10.9Q18.6 10.8 19 10.4Q19.3 10.1 20.4 9L20.7 8.7Q22.8 6.6 22.9 6.5Q23 6.3 23 6Q23 5.7 22.9 5.5Q22.8 5.4 20.7 3.3Q18.6 1.2 18.5 1.1Q18.3 1.1 18 1Q18 1 17.8 1ZM1.7 5.1Q1.4 5.2 1.2 5.4Q1 5.7 1 6Q1 6.4 1.3 6.7Q1.5 6.9 1.6 6.9Q1.7 7 2 7Q2.3 7 3.1 7Q4.2 7 4.4 7Q4.7 7.1 5.1 7.2Q6 7.6 6.6 8.5Q6.8 8.9 7 9Q7.1 9.1 7.4 9.2Q7.8 9.3 8.1 9.1Q8.4 8.9 8.5 8.5Q8.6 8.2 8.5 8Q8.5 7.8 8.3 7.4Q7.7 6.5 6.9 5.9Q6 5.3 5 5.1Q4.8 5 4.5 5Q4.3 5 3.2 5Q1.8 5 1.7 5.1ZM17.8 13Q17.5 13.1 17.3 13.3Q17.1 13.5 17 13.8Q17 14.1 17.1 14.4Q17.1 14.5 17.3 14.7Q17.5 14.9 18.4 15.7Q19.6 17 19.6 17Q19.6 17 17.6 17H17.5Q16 17 15.7 17Q15.4 16.9 15 16.8L15 16.8Q14.5 16.7 14.2 16.4Q13.8 16.1 13.4 15.6Q13 15 12.8 14.9Q12.6 14.8 12.3 14.8Q12.1 14.8 12 14.8Q12 14.8 11.9 14.9Q11.4 15.1 11.3 15.7Q11.3 15.9 11.4 16.1Q11.4 16.2 11.5 16.4L11.9 16.9Q12.2 17.3 12.5 17.6Q12.8 17.9 13.2 18.1Q14 18.7 15 18.9Q15.2 19 15.6 19L17.4 19Q19.6 19 19.6 19Q19.6 19 18.4 20.3Q17.5 21.1 17.3 21.3Q17.1 21.5 17.1 21.6Q17 21.9 17 22.2Q17.1 22.5 17.3 22.7Q17.6 23 18 23H18Q18.3 23 18.4 22.9Q18.6 22.8 19 22.4Q19.3 22.1 20.4 21L20.7 20.7Q22.8 18.6 22.9 18.5Q23 18.3 23 18Q23 17.7 22.9 17.5Q22.8 17.4 20.7 15.3Q18.6 13.2 18.5 13.1Q18.3 13.1 18 13Q18 13 17.8 13Z",
  "Radio": "M4.7 4Q4.5 4 4.3 4.2Q4.1 4.3 3.8 4.7Q1.5 7.3 1 10.8Q1 11.3 1 12Q1 12.7 1 13.2Q1.4 16.4 3.4 18.8Q3.6 19.1 3.9 19.5Q4.2 19.8 4.3 19.9Q4.5 20 4.6 20Q4.8 20.1 5 20.1Q5.4 20 5.6 19.7Q5.9 19.5 5.9 19.1Q5.9 18.8 5.8 18.7Q5.7 18.5 5.4 18.1Q4.6 17.2 4 16.2Q3 14.2 3 12Q3 9.8 4 7.8Q4.6 6.8 5.4 5.9Q5.7 5.5 5.8 5.3Q5.9 5.2 5.9 4.9Q5.9 4.6 5.7 4.3Q5.5 4 5.1 4Q4.9 3.9 4.7 4ZM18.8 4Q18.4 4.1 18.2 4.4Q18 4.7 18.1 5.1Q18.1 5.3 18.2 5.4Q18.3 5.6 18.6 5.9Q19.4 6.8 20 7.8Q21 9.8 21 12Q21 14.2 20 16.2Q19.4 17.2 18.6 18.1Q18.3 18.4 18.2 18.6Q18.1 18.7 18.1 18.9Q18 19.3 18.2 19.6Q18.4 19.8 18.7 20Q19 20.1 19.3 20Q19.5 20 19.7 19.8Q19.8 19.7 20.1 19.4Q22.5 16.8 22.9 13.2Q23 12.8 23 12Q23 11.3 22.9 10.8Q22.6 8 21.1 5.8Q20.8 5.4 20.4 4.9Q20 4.5 19.8 4.2Q19.6 4.1 19.3 4Q19 3.9 18.8 4ZM7.6 6.8Q7.3 6.8 6.9 7.2Q5.6 8.5 5.2 10.4Q5 11.2 5 12Q5 12.8 5.2 13.6Q5.5 15 6.4 16.2Q6.6 16.5 6.9 16.8Q7.2 17.1 7.3 17.1Q7.7 17.4 8.2 17.1Q8.6 16.9 8.7 16.4Q8.8 16.2 8.7 15.9Q8.6 15.7 8.4 15.4Q7.7 14.7 7.3 13.8Q7 13 7 12Q7 11 7.3 10.2Q7.7 9.3 8.4 8.6Q8.6 8.3 8.7 8.1Q8.8 7.8 8.7 7.6Q8.7 7.4 8.6 7.3Q8.6 7.2 8.5 7.1Q8.1 6.7 7.6 6.8ZM16.1 6.8Q15.8 6.8 15.5 7.1Q15.4 7.2 15.4 7.3Q15.3 7.4 15.3 7.6Q15.2 7.8 15.3 8.1Q15.4 8.3 15.6 8.6Q16.9 9.9 17 11.6Q17.1 13.8 15.6 15.4Q15.4 15.7 15.3 15.9Q15.2 16.2 15.3 16.4Q15.4 16.9 15.8 17.1Q16.2 17.4 16.7 17.1Q16.8 17.1 17.1 16.8Q17.8 16 18.3 15Q18.8 14 18.9 12.9Q19 12.3 19 11.7Q19 11 18.8 10.4Q18.5 9 17.6 7.8Q17.4 7.5 17.1 7.2Q16.8 6.9 16.7 6.9Q16.4 6.7 16.1 6.8ZM11.5 9Q10.9 9.1 10.3 9.5Q9.8 9.9 9.4 10.4Q9 11.2 9 12.1Q9 13 9.5 13.7Q10 14.4 10.9 14.8Q11.6 15.1 12.4 15Q13.2 14.9 13.8 14.4Q14.5 13.9 14.8 13.1Q15 12.6 15 12Q15 11.4 14.8 10.9Q14.5 10.2 13.9 9.7Q13.2 9.2 12.4 9Q12 9 11.5 9ZM12.4 11.1Q12.7 11.3 12.9 11.6Q12.9 11.7 13 11.7Q13 11.8 13 12Q13 12.2 13 12.3Q12.9 12.3 12.9 12.4Q12.7 12.7 12.4 12.9Q12.3 13 12 13Q11.7 13 11.6 12.9Q11.3 12.7 11.1 12.4Q11.1 12.3 11 12.3Q11 12.2 11 12Q11 11.8 11 11.7Q11.1 11.7 11.1 11.6Q11.3 11.2 11.7 11Q11.8 11 12 11Q12.3 11 12.4 11.1Z",
  "Download all": "M11.7 2Q11.3 2.2 11.1 2.6L11 2.7V12.6L9.3 10.9Q8.2 9.8 7.9 9.5Q7.5 9.1 7.4 9.1Q7.1 9 6.7 9Q6.4 9.1 6.2 9.4Q6 9.7 6 10.1V10.1Q6 10.3 6.1 10.4Q6.2 10.6 6.7 11.2L8.8 13.2Q11.4 15.8 11.5 15.9Q11.6 16 11.7 16Q11.8 16 12 16Q12.2 16 12.3 16Q12.3 16 12.4 15.9Q12.6 15.8 15.2 13.2Q17 11.4 17.4 11Q17.8 10.5 17.9 10.4Q18.1 10 17.9 9.6Q17.8 9.3 17.4 9.1Q17.2 9 17 9H16.9Q16.7 9 16.6 9.1Q16.4 9.2 16.1 9.5Q15.8 9.8 14.9 10.7L13 12.6V2.7L12.9 2.6Q12.7 2.3 12.4 2.1Q12.3 2 12 2Q11.8 2 11.7 2ZM2.7 14Q2.3 14.2 2.1 14.6L2 14.7L2 19.2Q2 19.6 2.1 19.7Q2.3 20.5 2.9 21.1Q3.4 21.7 4.3 21.9Q4.4 22 5.5 22L12 22L18.5 22Q19.5 22 19.7 21.9Q20.5 21.7 21.1 21.1Q21.7 20.5 21.9 19.7Q21.9 19.6 21.9 19.2L22 14.7L21.9 14.6Q21.7 14.3 21.4 14.1Q21.3 14.1 21.2 14Q21.2 14 21 14Q20.8 14 20.7 14Q20.6 14.1 20.6 14.1Q20.2 14.3 20.1 14.6L20 14.7L20 19.2L19.9 19.4Q19.7 19.9 19.2 20Q19 20 12 20Q5 20 4.8 20Q4.3 19.9 4.1 19.4L4 19.2L4 14.7L3.9 14.6Q3.7 14.3 3.4 14.1Q3.3 14 3 14Q2.8 14 2.7 14Z",
  "Keep downloaded": "M11.7 2Q11.3 2.2 11.1 2.6L11 2.7V12.6L9.3 10.9Q8.2 9.8 7.9 9.5Q7.5 9.1 7.4 9.1Q7.1 9 6.7 9Q6.4 9.1 6.2 9.4Q6 9.7 6 10.1V10.1Q6 10.3 6.1 10.4Q6.2 10.6 6.7 11.2L8.8 13.2Q11.4 15.8 11.5 15.9Q11.6 16 11.7 16Q11.8 16 12 16Q12.2 16 12.3 16Q12.3 16 12.4 15.9Q12.6 15.8 15.2 13.2Q17 11.4 17.4 11Q17.8 10.5 17.9 10.4Q18.1 10 17.9 9.6Q17.8 9.3 17.4 9.1Q17.2 9 17 9H16.9Q16.7 9 16.6 9.1Q16.4 9.2 16.1 9.5Q15.8 9.8 14.9 10.7L13 12.6V2.7L12.9 2.6Q12.7 2.3 12.4 2.1Q12.3 2 12 2Q11.8 2 11.7 2ZM2.7 14Q2.3 14.2 2.1 14.6L2 14.7L2 19.2Q2 19.6 2.1 19.7Q2.3 20.5 2.9 21.1Q3.4 21.7 4.3 21.9Q4.4 22 5.5 22L12 22L18.5 22Q19.5 22 19.7 21.9Q20.5 21.7 21.1 21.1Q21.7 20.5 21.9 19.7Q21.9 19.6 21.9 19.2L22 14.7L21.9 14.6Q21.7 14.3 21.4 14.1Q21.3 14.1 21.2 14Q21.2 14 21 14Q20.8 14 20.7 14Q20.6 14.1 20.6 14.1Q20.2 14.3 20.1 14.6L20 14.7L20 19.2L19.9 19.4Q19.7 19.9 19.2 20Q19 20 12 20Q5 20 4.8 20Q4.3 19.9 4.1 19.4L4 19.2L4 14.7L3.9 14.6Q3.7 14.3 3.4 14.1Q3.3 14 3 14Q2.8 14 2.7 14Z",
};

function menu(title, content) {
  say("");
  $("menu-title").textContent = title;
  $("menu").classList.toggle("broad", title === "Audio quality");
  $("menu-items").replaceChildren(...content);
  if (!$("menu").open) $("menu").showModal();
  place();
}

// Wide screens: the menu drops down where the click was, kept inside the window.
let point = [0, 0];
addEventListener("click", (event) => {
  const box = event.target.getBoundingClientRect?.();
  if (event.clientX || event.clientY) point = [event.clientX, event.clientY];
  else if (box) point = [box.left, box.bottom]; // the keyboard
}, true);
function place() {
  const { style, offsetWidth, offsetHeight } = $("menu");
  // A phone's sheet sits where the CSS puts it.
  if (phone.matches) return void (style.left = style.top = "");
  style.left = Math.max(8, Math.min(point[0], innerWidth - offsetWidth - 8)) + "px";
  style.top = Math.max(8, Math.min(point[1], innerHeight - offsetHeight - 8)) + "px";
}

// `song`: one, or a list of them.
async function saveMenu(song) {
  menu("Add to playlist", []);
  say("Loading…");
  try {
    const { playlists } = await api("library");
    say(playlists.length ? "" : "No playlists yet.", 0);
    const create = node("button", "choice", "+ New playlist");
    create.type = "button";
    create.addEventListener("click", async () => {
      $("menu").close();
      await newPlaylist(song);
    });
    menu("Add to playlist", [create, ...pinnedFirst(playlists).map((list) => {
      const button = node("button", "choice", list.title);
      button.type = "button";
      button.addEventListener("click", async () => {
        if (Array.isArray(song)) {
          $("menu").close();
          return saveSongs(song, list.id, list.title);
        }
        if (await send("add_to_playlist", { playlist: list.id, id: song.id })) {
          $("menu").close();
          say("Saved to " + list.title);
        }
      });
      return button;
    })]);
  } catch (error) {
    say(error.message, 8000);
  }
}

// Several songs into a playlist, each of them once.
async function saveSongs(songs, playlist, title) {
  const ids = songs.map((s) => s.id).filter((id) => !id.startsWith("local-"));
  if (!ids.length) return say("Only songs from YouTube Music can be saved.", 8000);
  say("Saving…");
  try {
    await api("add_to_playlist", { playlist, ids });
  } catch (error) {
    return say(error.message, 8000);
  }
  say("Saved to " + title + (ids.length < songs.length ? ". Only songs from YouTube Music can be saved." : ""), ids.length < songs.length ? 8000 : 4000);
  picks = null;
  drawPicks();
}

async function newPlaylist(song) {
  const title = await ask("Name of the new playlist", "Create", "");
  if (!title) return;
  if (Array.isArray(song)) {
    try {
      const { id } = await api("playlist/create", { title });
      await saveSongs(song, id, title);
      sidebar();
    } catch (error) {
      say(error.message, 8000);
    }
    return;
  }
  if (await send("playlist/create", { title, song: song?.id })) {
    say("Made " + title);
    sidebar();
    if (!$("v-library").hidden) library();
  }
}

function action(label, run) {
  const button = node("button", "chip", label);
  button.type = "button";
  if (MENU_ICONS[label]) button.prepend(icon(MENU_ICONS[label]));
  button.addEventListener("click", run);
  return button;
}

// Keeps an album or a playlist in the library, or lets it go. Only of playlists is it known here
// whether they are in it: an album's other choice is under More options.
function libraryActions({ id, album }) {
  if (!signedIn || ["LM", "FEmusic_liked_videos"].includes(id)) return [];
  const load = loads;
  const change = (on) => async () => {
    say("Saving…");
    if (!(await send("save_library", { id, kind: album ? "album" : "playlist", on }))) return;
    say(on ? "Saved to your library" : "Removed from your library");
    await sidebar();
    if (load === loads) page();
  };
  const has = myLists.some((list) => list.id === id);
  if (album) return [action("Save to library", change(true)), inMenu(action("Remove from library", change(false)))];
  return [action(has ? "Remove from library" : "Save to library", change(!has))];
}

// The buttons of a page there is no room for, behind three dots as in the app.
const inMenu = (button) => {
  button.dataset.more = "";
  return button;
};
function tuck() {
  const box = $("page-actions");
  box.querySelector(".more-options")?.remove();
  if (!box.querySelector("[data-more]")) return;
  const more = node("button", "chip more-options");
  more.type = "button";
  more.title = "More options";
  more.setAttribute("aria-label", "More options");
  more.append(icon(MORE));
  // In the app's order, whichever arrived first.
  const order = ["Play next", "Add to queue", "Export", "Share", "Keep downloaded", "Pin playlist", "Unpin playlist", "Hide from sidebar", "Show in sidebar"];
  const at = (button) => (order.indexOf(button.textContent) + 1 || 99);
  more.addEventListener("click", () => menu($("page-title").textContent, [...box.querySelectorAll("[data-more]")].sort((a, b) => at(a) - at(b)).map((button) => {
    const choice = node("button", "choice");
    choice.type = "button";
    if (button.hasAttribute("aria-pressed")) choice.setAttribute("aria-pressed", button.getAttribute("aria-pressed"));
    choice.append(icon(MENU_ICONS[button.textContent] || ""), node("span", "", button.textContent));
    choice.addEventListener("click", () => {
      $("menu").close();
      button.click();
    });
    return choice;
  })));
  box.append(more);
}

// All of a list's songs, once its later pages are here too. Null when the page was left meanwhile.
async function whole(data, load = loads) {
  if (data.more) say("Loading…", 0);
  while (data.more && !data.broken && load === loads) await new Promise((resolve) => setTimeout(resolve, 300));
  if (data.broken && load === loads) say("Couldn't load the whole list. Refresh the page and try again.", 8000);
  if (data.more) return null;
  say("");
  return data.tracks;
}
async function queueList(data, next) {
  const songs = await whole(data);
  if (songs && (await send("queue", { ids: songs.slice(0, 5000).map((song) => song.id), next }))) say(next ? "Playing next" : "Added to queue");
}
// The desktop's files, field for field (src/playlist_export.rs).
// shortcut: a song by several artists whose own names hold a comma is split wrong in the JSON; fix it when the player answers names one by one.
function exportFile({ title, id, description }, songs, kind) {
  const rows = songs.map((song, i) => ({
    position: i + 1,
    title: song.title,
    artists: artistIds(song).length > 1 ? song.artists.split(", ") : [song.artists || ""].filter(Boolean),
    album: song.album || null,
    durationSeconds: song.duration ?? null,
    videoId: song.id,
    url: "https://music.youtube.com/watch?v=" + song.id,
  }));
  if (kind === "json") return JSON.stringify({ name: title, id, description: description || null, trackCount: rows.length, tracks: rows }, null, 2);
  const cell = (text) => '"' + (/^[=+\-@\t\r\n]/.test(text) ? "'" : "") + text.replaceAll('"', '""') + '"'; // never a spreadsheet's formula
  return "\ufeffposition,title,artists,album,durationSeconds,videoId,url\r\n" + rows.map((r) => [r.position, cell(r.title), cell(r.artists.join(", ")), cell(r.album || ""), r.durationSeconds ?? "", '"' + r.videoId + '"', '"' + r.url + '"'].join(",") + "\r\n").join("");
}
function exportMenu(data) {
  menu("Export", [["Save as CSV…", "csv"], ["Save as JSON…", "json"]].map(([label, kind]) => {
    const choice = node("button", "choice", label);
    choice.type = "button";
    choice.addEventListener("click", async () => {
      $("menu").close();
      const songs = await whole(data);
      if (!songs) return;
      const file = node("a");
      file.href = URL.createObjectURL(new Blob([exportFile(data, songs, kind)], { type: kind === "csv" ? "text/csv" : "application/json" }));
      file.download = (data.title.replace(/[\\/:*?"<>|\p{Cc}]/gu, "_").replace(/[. ]+$/, "").slice(0, 100) || "playlist") + "." + kind;
      file.click();
      setTimeout(() => URL.revokeObjectURL(file.href), 60000);
    });
    return choice;
  }));
}
const shareList = (kind, id) => copy("https://music.youtube.com/" + (kind === "album" ? "browse/" + id : "playlist?list=" + id.replace(/^VL/, "")), "Link copied");

// Playlists pinned to the top of the side menu, the latest first, and those kept off it.
// shortcut: kept in this browser, as sort orders are; move them to the player when several devices should agree.
const kept = (name) => JSON.parse(localStorage.getItem(name) || "[]");
let myLists = []; // the account's playlists, as last answered
function pinnedFirst(lists) {
  const pins = kept("pins");
  const at = (list) => (pins.indexOf(list.id) + 1 || pins.length + 1);
  return [...lists].sort((a, b) => at(a) - at(b));
}
function sideChoices(id) {
  if (!myLists.some((list) => list.id === id)) return [];
  const flip = (name, on) => () => {
    const rest = kept(name).filter((one) => one !== id);
    localStorage.setItem(name, JSON.stringify(on ? [id, ...rest] : rest));
    if (name === "unlisted" && on) say("Hidden from the sidebar. Show it again from its menu in Library, Playlists.", 8000);
    drawSide();
    if (!$("v-library").hidden && libTab === "playlists") library();
  };
  const [pinned, off] = [kept("pins").includes(id), kept("unlisted").includes(id)];
  return [[pinned ? "Unpin playlist" : "Pin playlist", flip("pins", !pinned)], ...(phone.matches ? [] : [[off ? "Show in sidebar" : "Hide from sidebar", flip("unlisted", !off)]])]; // a phone has no side menu
}
// A right click on a playlist in the side menu or the Library; a long press on a phone.
function playlistMenu(list) {
  menu(list.title, [["Play", () => playItem({ ...list, kind: "playlist" })], ...sideChoices(list.id), ["Copy link", () => shareList("playlist", list.id)]].map(([label, run]) => {
    const choice = node("button", "choice");
    choice.type = "button";
    choice.append(icon(MENU_ICONS[label] || ""), node("span", "", label));
    choice.addEventListener("click", () => {
      $("menu").close();
      run();
    });
    return choice;
  }));
}
addEventListener("contextmenu", (event) => {
  // A song's is what its three dots open.
  const more = !document.querySelector(".picking") && event.target.closest?.(".songs > li, .cards > li")?.querySelector("[aria-label^='More for']");
  if (more) {
    event.preventDefault();
    return more.dispatchEvent(new MouseEvent("click", { bubbles: true, clientX: event.clientX, clientY: event.clientY }));
  }
  const id = event.target.closest?.("[data-list]")?.dataset.list;
  const list = myLists.find((one) => one.id === id);
  if (!list) return;
  event.preventDefault();
  point = event.clientX || event.clientY ? [event.clientX, event.clientY] : point;
  playlistMenu(list);
});

// What More options offers for every list, before its own.
function listChoices(data) {
  const id = data.id;
  const more = (label, run) => inMenu(action(label, run));
  return [
    ...(data.tracks.length ? [more("Play next", () => queueList(data, true)), more("Add to queue", () => queueList(data, false))] : []),
    ...(data.album ? [] : [more("Export", () => exportMenu(data))]),
    ...(id === "FEmusic_liked_videos" ? [] : [more("Share", () => shareList(data.album ? "album" : "playlist", id))]),
  ];
}
// The open playlist's own Pin and Hide buttons, as they are now.
function drawSideButtons() {
  const { kind, id } = pages.at(-1) || {};
  const box = $("page-actions");
  if (kind !== "playlist" || !box.childElementCount) return;
  for (const button of box.querySelectorAll("[data-side]")) button.remove();
  box.append(...sideChoices(id).map(([label, run]) => {
    const button = inMenu(action(label, run));
    button.dataset.side = "";
    return button;
  }));
  tuck();
}

// An album's or playlist's buttons, and what its songs' menus add.
function listActions(data) {
  const download = action("Download", () => send("download_list", { ids: data.tracks.map((s) => s.id), title: data.title, id: data.id, album: data.album }));
  const load = loads; // these belong to the page as drawn now
  if (!data.owned) return [[...libraryActions(data), download, ...listChoices(data)], () => []];
  const change = async (path, body) => {
    say("Saving…");
    if (await send("playlist/" + path, { id: data.id, ...body })) {
      say("Saved");
      if (load === loads) page();
      sidebar();
    }
  };
  const buttons = [
    download,
    ...listChoices(data),
    inMenu(action("Rename", async () => {
      const title = await ask("New name", "Rename", data.title);
      if (title) change("rename", { title, description: data.description || "" });
    })),
    inMenu(action("Delete playlist", async () => {
      if (!(await ask("Delete " + data.title + " from your YouTube Music account?", "Delete"))) return;
      if (await send("playlist/delete", { id: data.id })) {
        sidebar();
        if (load === loads) history.back();
      }
    })),
  ];
  const songs = data.tracks;
  // To another place in the playlist: shown at once, and loaded again if it didn't take.
  data.move = async (song, to) => {
    const from = songs.indexOf(song);
    if (from < 0 || to < 0 || to >= songs.length || to === from) return;
    songs.splice(to, 0, ...songs.splice(from, 1));
    data.tools.draw();
    if (!(await send("playlist/move", { id: data.id, set_id: song.set_id, before: songs[to + 1]?.set_id ?? null })) && load === loads) {
      const said = $("message").textContent;
      await page();
      say(said, 8000);
    }
  };
  return [buttons, (song) => {
    const i = songs.indexOf(song); // where it is now, not where it was drawn
    return [
      ["Remove from playlist", () => change("remove", { song: song.id, set_id: song.set_id || "" })],
      ...(song.set_id && !data.more && i > 0 ? [["Move up", () => data.move(song, songs.indexOf(song) - 1)]] : []),
      ...(song.set_id && !data.more && i < songs.length - 1 ? [["Move down", () => data.move(song, songs.indexOf(song) + 1)]] : []),
    ];
  }];
}

// Takes songs out of one's own playlist, one after the other.
const removeSongs = (data, load = loads) => async (songs) => {
  say("Saving…");
  await each(songs, "playlist/remove", (song) => ({ id: data.id, song: song.id, set_id: song.set_id || "" }), "Saved");
  const said = $("message").textContent; // done, or why not: loading the page again clears it
  sidebar();
  if (load !== loads) return;
  await page();
  say(said, 8000);
};

async function rate(id, rating) {
  const before = ratings.get(id);
  ratings.set(id, rating);
  rated();
  if (rating === "like" && !still()) {
    for (const heart of document.querySelectorAll('#like svg, [data-rate="like"] svg, [data-vote="like"][aria-pressed="true"][data-song="' + CSS.escape(id) + '"] svg')) {
      heart.animate([{ scale: 1 }, { scale: 1.25 }, { scale: 1 }], { duration: 195, easing: "ease-in-out" });
    }
  }
  sending.add(id);
  const sent = await send("like", { id, rating });
  sending.delete(id);
  // Set again: the reply may still carry the old rating.
  ratings.set(id, sent ? rating : before);
  rated();
  if (sent) say({ like: "Liked", dislike: "Disliked", none: "Rating removed" }[rating]);
}

// The ratings the server knows, for listed songs. Once per batch of new rows.
function loadRatings() {
  clearTimeout(ratingsTimer);
  ratingsTimer = setTimeout(async () => {
    try {
      for (const [id, rating] of Object.entries(await api("ratings"))) {
        if (!sending.has(id)) ratings.set(id, rating);
      }
      rated();
    } catch {
      // The rows just stay unmarked.
    }
  }, 100);
}

// Every list shows which song is playing; the queue marks its own place, songs can repeat there.
function markPlaying() {
  for (const button of document.querySelectorAll(":is(.songs, .songs-grid) li:not([data-queued]) > [data-vote='like']")) {
    button.parentElement.classList.toggle("current", button.dataset.song === state?.track?.id);
  }
  for (const card of document.querySelectorAll("[data-card]")) card.classList.toggle("current", card.dataset.card === state?.track?.id);
}

function rated() {
  markPlaying();
  drawPicked();
  for (const button of document.querySelectorAll("[data-vote]")) button.setAttribute("aria-pressed", String(ratings.get(button.dataset.song) === button.dataset.vote));
  const rating = ratings.get(state?.track?.id);
  for (const button of document.querySelectorAll("#like, [data-rate='like']")) button.setAttribute("aria-pressed", String(rating === "like"));
  for (const button of document.querySelectorAll("#dislike, [data-rate='dislike']")) button.setAttribute("aria-pressed", String(rating === "dislike"));
}

function songRows(tracks, extra = () => [], start = (song) => play(song.id)) {
  // Liked Music's songs are liked, though the server has only heard of those rated or played.
  if (pages.at(-1)?.id === "LM") for (const song of tracks) if (!ratings.has(song.id)) ratings.set(song.id, "like");
  loadRatings();
  for (const song of tracks) if ("saved" in song) savedHere.delete(song.id);
  return tracks.map((song, i) => {
    const item = row(song, () => start(song), () => songMenu(song, extra(song, i)));
    item.track = song;
    return item;
  });
}

const tapItem = (item) => () => (item.kind === "song" ? send("radio", { id: item.id }) : open(item.kind, item.id, item.title));

function itemRows(items) {
  return items.map((item) => row({ id: item.id, title: item.title, artists: item.subtitle, round: item.kind === "artist" }, tapItem(item)));
}

// A card's play button: a song starts, or pauses if it is the one playing; an album, a playlist
// or an artist plays from its first song.
async function playItem(item) {
  if (item.kind === "song") return item.id === state?.track?.id ? togglePlay() : tapItem(item)();
  if (!["album", "playlist", "artist"].includes(item.kind)) return tapItem(item)();
  say("Loading…");
  try {
    const data = await api(item.kind + "?id=" + encodeURIComponent(item.id));
    const first = data.tracks?.[0] || data.sections?.flatMap((s) => s.items || []).find((i) => i.kind === "song");
    if (!first) return say("No songs here.");
    await send("play", { id: first.id });
  } catch (error) {
    say(error.message, 8000);
  }
}

function playDisc(item) {
  const disc = node("button", "card-play");
  disc.type = "button";
  disc.setAttribute("aria-label", "Play " + item.title);
  disc.append(icon(PLAY));
  disc.addEventListener("click", () => playItem(item));
  return disc;
}

// A shelf's song as a row: who it's by and how often it was played.
function shelfRow(item) {
  const song = { id: item.id, title: item.title, explicit: item.explicit, round: item.kind === "artist", artists: [item.artists || item.subtitle, plays(item.plays)].filter(Boolean).join(" • "), artist_ids: artistIds(item) };
  return row(song, tapItem(item), item.kind === "song" ? () => songMenu({ ...item, artists: item.artists || item.subtitle }) : undefined);
}

function cardItem(item) {
  const entry = node("li", "");
  entry.dataset.by = artistIds(item).join(" ");
  const button = node("button", "card");
  button.type = "button";
  const image = node("img", item.kind === "artist" ? "round-art" : "");
  image.src = cover(item.id);
  image.alt = "";
  image.loading = "lazy";
  button.append(art(image), node("span", "name", item.title), node("span", "by", [item.subtitle, plays(item.plays)].filter(Boolean).join(" • ")));
  button.addEventListener("click", tapItem(item));
  entry.append(button, playDisc(item));
  if (item.not_interested && item.kind !== "song") {
    const more = node("button", "act card-more");
    more.type = "button";
    more.setAttribute("aria-label", "More for " + item.title);
    more.append(icon(MORE));
    more.addEventListener("click", () => menu(item.title, [menuChoice("Not interested", () => notInterested(item, entry))]));
    entry.append(more);
  }
  if (item.kind === "song") {
    entry.dataset.card = item.id;
    const more = node("button", "act card-more");
    more.type = "button";
    more.setAttribute("aria-label", "More for " + item.title);
    more.append(icon(MORE));
    more.addEventListener("click", () => songMenu(item, item.not_interested ? [["Not interested", () => notInterested(item, entry)]] : []));
    entry.append(more);
  }
  return entry;
}

// Sections of Home taken off it, by their title. Kept in this browser.
const hidden = new Set(JSON.parse(localStorage.getItem("hidden-home") || "[]"));
function hideSection(title, on) {
  if (on) hidden.add(title);
  else hidden.delete(title);
  localStorage.setItem("hidden-home", JSON.stringify([...hidden]));
  drawHidden();
}
// A settings card of what's hidden, [name, label, run] each, with a button that brings it back.
function hiddenList(id, list, none) {
  $(id).replaceChildren(...(list.length ? list.map(([name, label, run]) => {
    const line = node("div", "set-line");
    const button = node("button", "pill quiet", "Show");
    button.type = "button";
    button.setAttribute("aria-label", label);
    button.addEventListener("click", run);
    line.append(node("b", "", name), button);
    return line;
  }) : [node("p", "hint", none)]));
}
function drawHidden() {
  hiddenList("hidden-home", [...hidden].map((title) => [title, "Show " + title + " on Home", () => {
    hideSection(title, false);
    $("home").replaceChildren();
    feed("home");
  }]), "Nothing is hidden. To hide a section on Home, use the \u22ee next to its title.");
}
drawHidden();

// The hidden artists changed, here or on another device: the pages follow.
let shownHidden;
let shownHiddenSongs;
function hiddenChanged() {
  const songs = JSON.stringify(state.hidden_songs);
  if (songs !== shownHiddenSongs) {
    shownHiddenSongs = songs;
    for (const part of document.querySelectorAll(".hidden-songs")) part.hidden = !state.hidden_songs;
    if (state.hidden_songs) hiddenList("hidden-songs", [...state.hidden_songs].sort((a, b) => (a.title || a.id).localeCompare(b.title || b.id)).map((song) => [song.title || song.id, "Show " + (song.title || song.id), () => hideSong(song, false)]), "No songs are hidden. To hide one, use Hide song in its menu.");
    if (!$("v-settings").hidden) findSettings();
  }
  const key = JSON.stringify(state.hidden_artists);
  if (key === shownHidden) return;
  const before = shownHidden && JSON.parse(shownHidden).length;
  shownHidden = key;
  hiddenList("hidden-artists", [...state.hidden_artists].sort((a, b) => a.name.localeCompare(b.name)).map(({ name, ids }) => [name, "Show " + name, () => hideArtist(ids, false)]), "No artists are hidden. To hide one, use Hide artist on their page or in a song's menu.");
  if (before === undefined) return;
  again = null;
  for (const button of document.querySelectorAll("[data-hide-artist]")) button.lastChild.textContent = hiddenBy([button.dataset.hideArtist]) ? "Unhide artist" : "Hide artist";
  if (state.hidden_artists.length < before) {
    // Their songs come back with a new answer.
    for (const name of ["home", "explore"]) {
      $(name).replaceChildren();
      if (!$("v-" + name).hidden) feed(name);
    }
    if (!$("v-page").hidden && pages.at(-1).kind !== "artist") page();
    return;
  }
  // Out of every list but the queue, and a hidden artist's own page, album or playlist.
  const { kind, id } = pages.at(-1) || {};
  const own = hiddenBy([id, ...$("page").dataset.by.split(" ")]) || (["album", "playlist"].includes(kind) && [...$("page").querySelectorAll(".songs > li")].every((item) => hiddenBy(item.dataset.by.split(" "))));
  for (const item of document.querySelectorAll("main li[data-by]:not([data-by=''], #queue > li)")) {
    if (hiddenBy(item.dataset.by.split(" ")) && !(own && item.closest("#page"))) item.remove();
  }
}
const homeShelves = (sections) => sections.filter((s) => !hidden.has(s.title)).map((s) => shelf({ ...s, home: true }));

// The first of Explore's is a pick of the new releases.
const exploreShelves = (sections) => sections.map((s, i) => shelf({ ...s, all: !i && s.items && (() => open("newreleases", "", "New albums and singles")) }));

// All of a shelf's songs, from its first: they take the queue's place.
const playAll = (songs) => send("play_list", { ids: songs.map((s) => s.id), index: 0 });

// The country Explore's charts below are for, and the others there are charts for.
function countryPicker({ title, countries }) {
  const label = node("label", "country");
  const pick = node("select", "");
  pick.setAttribute("aria-label", title);
  pick.title = title;
  pick.append(...countries.map((c) => new Option(c.name, c.code, c.on, c.on)));
  pick.addEventListener("change", async () => {
    const turn = (turns.explore = (turns.explore || 0) + 1);
    say("Loading…");
    try {
      const data = await api("charts", { country: pick.value });
      if (turn !== turns.explore) return;
      say("");
      $("explore").replaceChildren(...exploreShelves(data.sections));
      $("explore").querySelector(".country select")?.focus();
    } catch (error) {
      if (turn !== turns.explore) return;
      pick.value = countries.find((c) => c.on)?.code;
      say(error.message, 8000);
    }
  });
  label.append(pick);
  return label;
}

function shelf({ title, items, moods, rows, speed_dial, more_params, countries, strapline, home, all, shelf: releases }) {
  if (countries) return countryPicker({ title, countries });
  const section = node("section", "shelf");
  const head = node("div", "shelf-head");
  const list = node("ul", moods ? "moods" : speed_dial ? "cards dial" : rows ? "cards songs-grid" : "cards");
  head.append(node("h2", "", title));
  const pill = (label, run) => {
    const button = node("button", "pill quiet", label);
    button.type = "button";
    button.addEventListener("click", run);
    head.append(button);
  };
  if (speed_dial) {
    pill("History", () => open("history", "", "History"));
    if (home) pill("More", () => {
      again = null;
      open("listenagain", more_params || "", "Listen again");
    });
  }
  if (all) pill("Show all", all);
  // An artist's further releases, some at a time (src/ui/pages.rs, a.releases).
  if (releases !== undefined) {
    const { id } = pages.at(-1);
    pill("More releases", async () => {
      const button = head.querySelector(".pill");
      button.disabled = true;
      button.textContent = "Loading…";
      try {
        const next = await api("artist/releases", { id, shelf: releases });
        const first = list.childElementCount;
        list.append(...next.items.map(cardItem));
        const to = list.children[first];
        if (to) list.scrollTo({ left: to.offsetLeft - list.firstChild.offsetLeft, behavior: still() ? "auto" : "smooth" });
        if (!next.more) return button.remove();
        button.textContent = "More releases";
      } catch (error) {
        button.textContent = "Try again";
        button.title = "Couldn't load. " + error.message;
      }
      button.disabled = false;
    });
  }
  if (rows && items?.length && items.every((item) => item.kind === "song")) pill("Play all", () => playAll(items.filter((item) => !hiddenBy(artistIds(item)) || hiddenBy([pages.at(-1)?.id]))));
  if (moods) {
    list.append(...moods.map((mood) => {
      const entry = node("li", "");
      const button = node("button", "mood", mood.title);
      button.type = "button";
      button.style.borderLeftColor = mood.color;
      button.addEventListener("click", () => open("mood", mood.params, mood.title));
      entry.append(button);
      return entry;
    }));
  } else {
    for (const [label, name, way] of [["Scroll left", "left", -1], ["Scroll right", "right", 1]]) {
      const arrow = node("button", "round arrow");
      arrow.type = "button";
      arrow.setAttribute("aria-label", label + " in " + title);
      arrow.append(icon(document.querySelector("#i-" + name + " path").getAttribute("d")));
      arrow.addEventListener("click", () => way > 0 && releases !== undefined && arrow.classList.contains("end") ? head.querySelector(".pill:not(:disabled)")?.click() : list.scrollBy({ left: way * (list.clientWidth + parseFloat(getComputedStyle(list).columnGap)), behavior: "smooth" }));
      head.append(arrow);
    }
    // An arrow with nothing left on its side turns faint.
    const [left, right] = head.querySelectorAll(".arrow");
    const ends = () => {
      // Columns near 360 that fill the width (src/ui/pages.rs, song_grid).
      if (rows) list.style.setProperty("--cols", Math.max(1, Math.round((list.clientWidth + 16) / 376)));
      // One row when two wouldn't reach the edge (speed_dial_rows, there too).
      if (speed_dial) list.classList.toggle("row", Math.ceil(items.length / 2) < Math.floor((list.clientWidth + 18) / 198));
      left.classList.toggle("end", list.scrollLeft < 2);
      right.classList.toggle("end", list.scrollLeft + list.clientWidth > list.scrollWidth - 2);
      head.classList.toggle("whole", list.scrollWidth <= list.clientWidth + 2);
    };
    list.addEventListener("scroll", ends, { passive: true });
    new ResizeObserver(ends).observe(list);
    list.append(...(rows ? items.map(shelfRow) : items.map(cardItem)));
    if (rows) loadRatings();
  }
  if (home) {
    const more = node("button", "round shelf-more");
    more.type = "button";
    more.setAttribute("aria-label", "Options for " + title);
    more.append(icon(MORE));
    more.addEventListener("click", () => {
      const hide = node("button", "choice");
      hide.type = "button";
      hide.append(icon(CROSS), node("span", "", "Hide this section"));
      hide.addEventListener("click", () => {
        $("menu").close();
        hideSection(title, true);
        section.remove();
        say(title + " is hidden. To bring it back, see Settings, Content & ratings.");
      });
      menu(title, [hide]);
    });
    head.append(more);
  }
  if (strapline) section.append(node("p", "strapline", strapline));
  section.append(head, list);
  return section;
}

// A long playlist's later pages, added as the player gets them.
async function rest(data, list, alive) {
  let done = false;
  while (!done && alive()) {
    await new Promise((resolve) => setTimeout(resolve, 1000));
    try {
      const next = await api("playlist_more?load=" + data.more + "&from=" + (data.tracks.length - data.first));
      if (!alive()) return;
      done = next.done;
      const before = data.tracks.length;
      data.tracks.push(...next.tracks);
      list.append(...songRows(next.tracks, (song, i) => data.extra?.(song, before + i) || [], data.tools?.start));
      if (done) data.more = null;
      data.tools?.draw();
      // The song a long playlist got to may only have come with these.
      const late = data.resume && !$("page-actions").querySelector("[data-resume]") && resumeButton(data.tracks, data.tools, data.resume);
      if (late) $("page-actions").querySelector(".primary")?.after(late);
    } catch (error) {
      data.broken = true;
      return say(error.message, 8000);
    }
  }
}

// In place of a page that couldn't load.
function failed(error, retry) {
  const box = node("div", "failed");
  const button = node("button", "pill quiet", "Try again");
  button.type = "button";
  button.addEventListener("click", retry);
  box.append(node("p", "hint", "Couldn't load this page. " + error.message), button);
  return box;
}

// Home and Explore, fetched once until the account changes.
const turns = {}; // the latest request for each, so a late reply is dropped
async function feed(name, params) {
  const box = $(name);
  // `params`: a mood chip's page of Home. "" is plain Home again.
  if (params === undefined && box.childElementCount && !box.querySelector(".failed")) return;
  const turn = (turns[name] = (turns[name] || 0) + 1);
  say("");
  const chips = box.querySelector(":scope > .chips");
  const old = [...box.children].filter((child) => !child.matches(".cards, .failed"));
  const waiting = skeletonList("cards");
  box.replaceChildren(...(chips ? [chips] : []), waiting);
  try {
    const query = params ? "?params=" + encodeURIComponent(params) : "";
    const data = await api(name === "explore" ? "home?explore=1" : "home" + query);
    if (turn !== turns[name]) return;
    say(data.sections.length ? "" : "Nothing here yet.", 0);
    box.replaceChildren(...(data.chips?.length ? [moodChips(data.chips)] : []), ...(name === "home" ? homeShelves(data.sections) : exploreShelves(data.sections)));
    // The rest of Home, a page at a time, as the app loads it further down.
    for (let more = data.more, pages = 0; more && pages < 6 && turn === turns[name]; pages++) {
      const next = await api("home?more=" + encodeURIComponent(more)).catch(() => null);
      if (!next || turn !== turns[name]) break;
      box.append(...homeShelves(next.sections));
      more = next.more;
    }
  } catch (error) {
    if (turn !== turns[name]) return;
    const shown = old.some((child) => child.matches(".shelf"));
    box.replaceChildren(...old, ...(shown ? [] : [failed(error, () => feed(name, params))]));
    if (!shown) return;
    for (const chip of chips?.children || []) chip.setAttribute("aria-pressed", "false");
    say(error.message, 8000);
  }
}

function moodChips(chips) {
  const row = node("div", "chips");
  row.append(...chips.map((chip) => {
    const button = action(chip.title, () => {
      const on = button.getAttribute("aria-pressed") !== "true";
      for (const other of row.children) other.setAttribute("aria-pressed", String(on && other === button));
      feed("home", on ? chip.params : "");
    });
    button.setAttribute("aria-pressed", String(chip.selected));
    return button;
  }));
  return row;
}

function open(kind, id, title) {
  if ($("now").open) $("now").close();
  // These are tabs of the Library; a phone has them as pages.
  if (["history", "downloads"].includes(kind) && !phone.matches) {
    libTab = kind;
    select("library");
    return remember();
  }
  pages.push({ kind, id, title });
  view("page");
  remember();
  page();
}

// Each place gone to is a history entry, so the phone's Back returns to the one before.
// (A dialog closes on Back by itself.)
function remember() {
  history.pushState({ tab, pages: pages.slice(), lib: libTab }, "");
}

// Listen again's own page: what has loaded so far, kept for going back to it.
let again = null;
let nearEnd;
// The next page into `mine`, one at a time. "" asks for the first, null is the end.
const moreAgain = (mine, params) => (mine.loading ||= (async () => {
  const { more } = mine;
  try {
    const data = await api("listenagain?" + (more ? "more=" + encodeURIComponent(more) : "params=" + encodeURIComponent(params)));
    mine.used.add(more);
    // A token that comes back again ends the list too.
    mine.more = data.more && !mine.used.has(data.more) ? data.more : null;
    mine.items.push(...data.items.filter((item) => !hiddenBy(artistIds(item))));
  } finally {
    mine.loading = null;
  }
})());
async function listenAgain(params, load) {
  const mine = (again = again?.params === params ? again : { params, items: [], more: "", used: new Set() });
  const list = node("ul", "cards wrap");
  $("page").replaceChildren(list);
  let drawn = 0;
  const draw = () => {
    list.append(...mine.items.slice(drawn).map(cardItem));
    shuffleAgain(mine);
    drawn = mine.items.length;
    if (mine.more === null) return drawn || say("Nothing here yet.", 0);
    if (!drawn) return next();
    // The page after, once the end is less than a screen away. The page scrolls by itself on a
    // wide screen, with the window on a phone.
    nearEnd = new IntersectionObserver(([end]) => end.isIntersecting && next(), { root: phone.matches ? null : $("v-page"), rootMargin: "600px" });
    nearEnd.observe(list.lastChild);
  };
  const next = async () => {
    nearEnd?.disconnect();
    const waiting = skeletons();
    list.append(...waiting);
    try {
      await moreAgain(mine, params);
    } catch (error) {
      if (load === loads) say(error.message, 8000);
      return;
    } finally {
      for (const item of waiting) item.remove();
    }
    if (load === loads) draw();
  };
  draw();
}

async function page() {
  if (!pages.length) return;
  const { kind, id, title } = pages.at(-1);
  const load = ++loads;
  nearEnd?.disconnect();
  $("page").dataset.by = "";
  $("page-title").textContent = title;
  // An artist page moves the buttons under its banner.
  $("page-head").append($("page-actions"));
  $("v-page").classList.remove("artist", "collection");
  $("page").replaceChildren(skeletonList(kind === "artist" || kind === "mood" || kind === "newreleases" ? "cards" : "songs"));
  $("page-actions").replaceChildren();
  // Not the last page's cover while this one loads.
  $("page-cover").onerror = null;
  delete $("page-cover").dataset.failed;
  $("page-cover").src = BLANK;
  stopPicking();
  say("");
  if (kind === "listenagain") return listenAgain(id, load);
  try {
    moodTitle = title;
    // Its buttons ask whether it is in the library.
    const [data] = await Promise.all([api(kind === "history" || kind === "downloads" ? kind : kind + "?id=" + encodeURIComponent(id)), listsKnown]);
    if (load !== loads) return;
    $("page-title").textContent = data.title || title;
    $("page").dataset.by = (data.by || []).join(" ");
    if (data.sections) {
      say(data.sections.length ? "" : "Nothing here yet.", 0);
      $("page").replaceChildren(...data.sections.map(shelf));
      if (kind === "artist") artistPage(data, id);
    } else {
      say(data.tracks.length ? "" : "No songs here.", 0);
      // An album names its own artists once, over the list.
      if (kind === "album") for (const song of data.tracks) song.own = (data.byline || "").split(" • ").includes(song.artists);
      const list = node("ul", "songs");
      if (kind === "album" || kind === "playlist") collectionHead(data, kind, id);
      list.classList.toggle("numbered", kind === "album");
      if ((kind === "album" || kind === "playlist") && data.tracks.length) {
        const [buttons, extra] = listActions(data);
        const tools = (data.tools = songTools(list, data, { key: kind === "playlist" && id, own: id === "LM" ? "Recently liked" : undefined, newest: id === "LM", remove: data.owned && removeSongs(data) }));
        // Sorted, a song's neighbors aren't the playlist's: it can't be moved.
        data.extra = (song, i) => extra(song, i).filter(([label]) => !tools.sort() || !label.startsWith("Move"));
        $("page-actions").replaceChildren(...playButtons(data.tracks, tools, data.resume), tools.select, ...buttons, ...(phone.matches ? [] : [tools.box]));
      }
      tuck();
      drawSideButtons();
      list.append(...songRows(data.tracks, data.extra, data.tools?.start));
      if (kind === "history") olderListens(data, list, () => load === loads);
      // A phone's buttons are one row to swipe: these go under it.
      $("page").replaceChildren(...(data.tools && phone.matches ? [data.tools.box] : []), list);
      data.tools?.draw();
      if (data.more) {
        data.first = data.tracks.length;
        rest(data, list, () => load === loads).then(() => load === loads && kind !== "history" && pageMeta(data));
      }
    }
  } catch (error) {
    if (load !== loads) return;
    $("page").replaceChildren(failed(error, page));
  }
}

// The cover, what it is, and how long it plays, beside the title.
function pageMeta(data) {
  const seconds = data.tracks.reduce((sum, song) => sum + (song.duration || 0), 0);
  const [hours, minutes] = [Math.floor(seconds / 3600), Math.floor(seconds / 60) % 60];
  const long = (hours ? [hours + " hr", minutes && minutes + " min"] : [minutes && minutes + " min", seconds % 60 && seconds % 60 + " sec"]).filter(Boolean).join(", ");
  const count = data.tracks.length + (data.tracks.length === 1 ? " song" : " songs");
  // The line above has YouTube Music's own count. A long list is still coming in: its length would be wrong.
  $("page-meta").textContent = data.more ? "" : [data.counted ? "" : count, long].filter(Boolean).join(" • ");
}
function collectionHead(data, kind, id) {
  $("v-page").classList.add("collection");
  $("page-kind").textContent = kind;
  $("page-by").textContent = data.byline || "";
  pageMeta(data);
  const about = $("page-about");
  about.hidden = !data.description;
  about.textContent = data.description || "";
  about.setAttribute("aria-expanded", "false");
  const image = $("page-cover");
  image.onerror = () => {
    image.onerror = null;
    if (data.tracks[0]) image.src = largeCover(data.tracks[0].id);
  };
  image.src = largeCover(id);
}

function resumeButton(songs, tools, resume) {
  const song = resume && resume !== state?.track?.id && songs.slice(1).find((one) => one.id === resume);
  if (!song) return null;
  const button = action("Resume", () => tools.start(song));
  button.title = "Continue from " + song.title;
  button.dataset.resume = "";
  return button;
}

// Play, Shuffle and Radio, for a list of songs the player has just answered, in the order `tools` shows it.
function playButtons(songs, tools, resume) {
  if (!songs.length) return [];
  const start = (at) => (tools ? tools.start(tools.order()[at]) : send("play", { id: songs[at].id }));
  const buttons = [
    action("Play", () => start(0)),
    action("Shuffle", async () => {
      if (await start(Math.floor(Math.random() * songs.length))) send("shuffle", {});
    }),
    action("Radio", () => send("radio", { id: songs[0].id })),
  ];
  buttons[0].classList.add("primary");
  // Played partway and left for something else: on from the song it got to.
  const button = resumeButton(songs, tools, resume);
  if (button) buttons.splice(1, 0, button);
  return buttons;
}

// As ytm-rs: a banner with the name, Play / Shuffle / Radio, and Top songs as a list.
function artistPage(data, id) {
  const top = data.sections.find((section) => section.title === "Top songs");
  const songs = (top?.items || []).map((item) => ({ ...item, artists: item.subtitle }));
  const head = node("div", "hero");
  if (data.banner) {
    const image = node("img", "");
    image.src = cover("banner-" + id);
    image.alt = "";
    head.append(image);
  }
  const count = [data.subscribers && compact.format(data.subscribers) + " subscribers", data.monthly && compact.format(data.monthly) + " monthly listeners"].filter(Boolean).join(" • ");
  head.append(node("p", "hero-name", data.title), node("p", "hint", count));
  $("page").prepend(head);
  $("v-page").classList.add("artist");
  if (songs.length) {
    const section = node("section", "shelf");
    const list = node("ul", "songs");
    list.append(...songRows(songs));
    const title = node("div", "shelf-head");
    title.append(node("h2", "", top.title));
    // The list behind them, when the player names it.
    if (data.top_playlist) {
      const all = node("button", "pill quiet", "Show all");
      all.type = "button";
      all.addEventListener("click", () => open("playlist", data.top_playlist, top.title));
      title.append(all);
    }
    section.append(title, list);
    head.parentNode.children[1 + data.sections.indexOf(top)].replaceWith(section);
  }
  if (data.description) {
    const about = node("section", "shelf");
    const words = node("p", "about", data.description);
    const more = node("button", "more", "More");
    more.type = "button";
    more.addEventListener("click", () => {
      more.textContent = words.classList.toggle("whole") ? "Less" : "More";
    });
    about.append(node("h2", "", "About"), words, more);
    $("page").append(about);
    more.hidden = words.scrollHeight <= words.clientHeight + 1;
  }
  $("page-actions").replaceChildren(...playButtons(songs), ...(data.channel ? [subscribeButton(data)] : []), hideButton(data));
  head.after($("page-actions"));
}

function subscribeButton(data) {
  const button = action(data.subscribed ? "Subscribed" : "Subscribe", async () => {
    if (!signedIn) return say("Sign in to subscribe");
    // A second press now wouldn't count.
    button.disabled = true;
    if (await send("subscribe", { id: data.channel, on: !data.subscribed })) data.subscribed = !data.subscribed;
    button.replaceWith(subscribeButton(data));
  });
  return button;
}

function hideButton({ title, ids }) {
  const button = action("Hide artist", () => hideArtist(ids, !hiddenBy(ids), title));
  button.querySelector("svg")?.remove();
  button.dataset.hideArtist = ids[0];
  if (hiddenBy(ids)) button.lastChild.textContent = "Unhide artist";
  return button;
}

// A heading of what a search found: Songs with the button that plays them. `back`: over a
// page of one kind, with the way back to all of it (a phone has the filters for that).
function foundHead(title, tracks, back) {
  const head = node("div", "songs-head");
  if (back) {
    const button = node("button", "round desk-only", "");
    button.type = "button";
    button.setAttribute("aria-label", "Back to all results");
    button.append(icon(document.querySelector("#i-left path").getAttribute("d")));
    button.addEventListener("click", () => setFilter("all"));
    head.classList.add("back");
    head.append(button);
  }
  head.append(node("h2", "", title));
  if (tracks?.length) head.append(playButtons(tracks)[0]);
  if (!back) {
    const all = node("button", "pill quiet desk-only", "Show all");
    all.type = "button";
    all.addEventListener("click", () => setFilter("songs"));
    head.append(all);
  }
  return head;
}

// Search's "All": the top result beside a few songs, then a shelf of each kind.
function searchAll(data) {
  const parts = [];
  if (data.top) {
    const item = data.top;
    const card = node("button", "top-card");
    card.type = "button";
    const image = node("img", item.kind === "artist" ? "round-art" : "");
    image.src = cover(item.id);
    image.alt = "";
    card.append(image, node("span", "name", item.title), node("span", "by", item.subtitle));
    card.addEventListener("click", tapItem(item));
    const box = node("section", "top-result");
    const frame = node("div", "top-box");
    frame.append(card, playDisc(item));
    box.append(node("h2", "", "Top result"), frame);
    parts.push(box);
  }
  if (data.tracks.length) {
    const box = node("section", "top-songs");
    const list = node("ul", "songs");
    list.append(...songRows(data.tracks));
    box.append(foundHead("Songs", data.tracks), list);
    parts.push(box);
  }
  for (const [title, items] of [["Artists", data.artists], ["Albums", data.albums], ["Playlists", data.playlists]]) {
    if (items.length) parts.push(shelf({ title, items, all: () => setFilter(title.toLowerCase()) }));
  }
  return parts;
}

// Which of the Library's faces shows.
function face(name) {
  for (const id of ["signin", "playlists-box"]) $(id).hidden = id !== name;
}

async function library() {
  if (!signedIn) return face("signin");
  face("playlists-box");
  say("");
  $("playlists").querySelector(".failed")?.remove();
  if (!$("playlists").childElementCount) $("playlists").replaceChildren(...skeletons());
  try {
    const playlists = pinnedFirst((await api("library")).playlists);
    if (libTab === "playlists") say(playlists.length ? "" : "No playlists yet.", 0);
    // Unchanged rows stay, or they would arrive a second time.
    const key = JSON.stringify(playlists);
    if ($("playlists").dataset.key !== key || !$("playlists").querySelector(".card")) {
      $("playlists").dataset.key = key;
      $("playlists").replaceChildren(...playlists.map((list) => cardItem({ kind: "playlist", ...list })));
      playlists.forEach((list, i) => ($("playlists").children[i].dataset.list = list.id));
    }
  } catch (error) {
    for (const item of $("playlists").querySelectorAll(".skeleton")) item.remove();
    if ($("playlists").childElementCount) return say(error.message, 8000);
    const item = node("li", "failed");
    item.append(failed(error, library));
    $("playlists").append(item);
  }
}

// Signed out, the side menu asks to sign in, but not beside the Library, which asks itself.
function asks() {
  $("side-ask").hidden = signedIn !== false || (!$("v-library").hidden && !["downloads", "cached"].includes(libTab));
}
$("side-signin").addEventListener("click", () => {
  libTab = "playlists";
  select("library");
  remember();
});

// The account's playlists, down the side on a wide screen.
let listsKnown; // once: settled when `myLists` was first asked for
const sidebar = () => {
  const asked = loadSide();
  listsKnown ||= Promise.race([asked, new Promise((resolve) => setTimeout(resolve, 3000))]); // a page doesn't wait longer for it
  return asked;
};
async function loadSide() {
  $("side-lists").hidden = !signedIn;
  asks();
  if (!signedIn) {
    myLists = [];
    return drawSide();
  }
  try {
    myLists = (await api("library")).playlists;
    drawSide();
  } catch {
    // Library says what went wrong when it's opened.
  }
}
function drawSide() {
  const [pins, off] = [kept("pins"), kept("unlisted")];
  // A click on the cover plays the list, one on its name opens it.
  $("side-playlists").replaceChildren(...pinnedFirst(myLists).filter((list) => !off.includes(list.id)).map((list) => {
    const entry = row({ id: list.id, title: list.title, artists: list.subtitle }, (event) => {
      if (event.detail && event.target.closest(".art")) playItem({ kind: "playlist", id: list.id, title: list.title });
      else open("playlist", list.id, list.title);
    });
    entry.dataset.list = list.id;
    if (pins.includes(list.id)) {
      const pin = icon(MENU_ICONS["Pin playlist"]);
      pin.classList.add("pinned");
      entry.append(pin);
    }
    return entry;
  }));
  drawSideButtons();
}

// A slider's value in words (src/ui/pages.rs: times, semitones, reverb_amount, stereo_settings).
function readout(key, value) {
  value = Math.round(value * 100) / 100;
  if (key === "speed") return value + "×";
  if (key === "reverb" || key === "bass") return value ? value + "%" : "Off";
  if (key === "balance") return value ? (value < 0 ? "L " : "R ") + Math.abs(value) : "Center";
  return (value > 0 ? "+" : value < 0 ? "−" : "") + Math.abs(value);
}

function applySettings(next) {
  settings = next;
  for (const box of document.querySelectorAll("[data-setting]")) {
    const value = settings[box.dataset.setting];
    if (box.type === "checkbox") box.checked = Boolean(value);
    else box.value = String(value);
  }
  for (const out of document.querySelectorAll("[data-out]")) out.textContent = readout(out.dataset.out, settings[out.dataset.out]);
  if (!$("preset").length) $("preset").append(...settings.presets.map((name) => new Option(name)), new Option("Custom", ""));
  $("preset").value = settings.preset || "";
  for (const slider of document.querySelectorAll("[data-band]")) slider.value = settings.eq[slider.dataset.band];
  drawCurve();
  // As in the app: what the equalizer does waits until it is on.
  for (const row of document.querySelector('[data-setting="equalizer"]').closest("label").parentElement.children) if (!row.querySelector('[data-setting="equalizer"], [data-own]')) row.inert = !settings.equalizer;
  for (const box of $("v-settings").querySelectorAll("[data-wait]")) box.disabled = false;
  $("lyrics-toggle").hidden = settings.lyrics === false;
  if (settings.lyrics === false) showLyrics(false);
  fillRanges();
}

async function loadSettings() {
  try {
    applySettings(await api("settings"));
  } catch (error) {
    say(error.message, 8000);
  }
}

function showLyrics(on) {
  $("lyrics").hidden = !on;
  $("lyrics-resume").hidden = !on;
  $("lyric-tools").hidden = !on;
  $("cover").hidden = on;
  $("lyrics-toggle").setAttribute("aria-pressed", String(on));
  if (on) {
    lyrics = null; // opening again retries a failed fetch
    follow();
  }
}

// The line's text with each timed word in its own span, the gaps between kept as they are.
// Parts of one word, with no space between, stay on one line unless it is longer than 20 letters.
function lyricLine(line) {
  const p = node("p", "");
  const text = line.text || "♪";
  let done = 0;
  let group = null;
  for (const [start, end, word] of line.words || []) {
    const at = word.trim() ? text.indexOf(word.trim(), done) : -1;
    if (at < 0) continue;
    const span = node("span", "", word.trim());
    span.dataset.start = start;
    span.dataset.end = end;
    span.dataset.word = word.trim();
    if (at > done || !group) {
      group = node("span", "word");
      p.append(text.slice(done, at), group);
    }
    group.append(span);
    group.classList.toggle("whole", group.textContent.length <= 20);
    done = at + word.trim().length;
  }
  p.append(text.slice(done));
  for (const extra of [line.roman, line.trans]) {
    if (extra) p.append(node("small", "", extra));
  }
  return p;
}

function lyricTools(data) {
  $("lyric-source").replaceChildren(...(data.sources || []).map((s) => new Option(s.name, s.key, false, s.key === data.source)));
  $("lyric-source").hidden = !data.sources?.length;
  if (data.languages && !$("lyric-target").length) $("lyric-target").append(...data.languages.map(([code, name]) => new Option(name, code)));
  $("lyric-target").value = data.target || "en";
  $("lyric-offset").textContent = (data.offset > 0 ? "+" : "") + (data.offset || 0).toFixed(1) + " s";
  $("lyric-roman").setAttribute("aria-pressed", String(Boolean(data.roman)));
  $("lyric-trans").setAttribute("aria-pressed", String(Boolean(data.trans)));
}

async function setLyrics(change) {
  await send("lyrics", change);
  follow();
}

let heard = 0; // when `state` arrived

// The line being sung sits a little above the middle; the lines glide to it, starting half a
// second before it is sung (karaoke.rs: anchor .37, .75 s, scroll_offset .5). Scrolled by hand,
// they stay where they were put until "Resume autoscroll".
let glided = null;
let browsing = false;
function markLine(position) {
  const box = $("lyrics");
  const lineAt = (time) => box.children[lyrics.lines.findLastIndex((line) => line.time !== null && line.time + (lyrics.offset || 0) <= time)];
  const now = lineAt(position);
  if (now !== box.querySelector(".now")) {
    box.querySelector(".now")?.classList.remove("now");
    now?.classList.add("now");
    splitLetters(now);
  }
  const next = lineAt(position + 0.5);
  if (!next || next === glided || browsing) return;
  const jump = !glided?.isConnected;
  glided = next;
  const before = box.scrollTop;
  box.scrollTop = next.offsetTop + next.offsetHeight / 2 - (box.clientHeight + parseFloat(getComputedStyle(box).marginBottom)) * 0.37;
  const by = box.scrollTop - before;
  if (!by || jump || still() || Math.abs(by) > box.clientHeight) return;
  const view = box.scrollTop;
  for (const line of box.children) {
    if (line.offsetTop + line.offsetHeight < view - Math.abs(by) || line.offsetTop > view + box.clientHeight + Math.abs(by)) continue;
    line.animate([{ translate: "0 " + by + "px" }, { translate: "0 0" }], { duration: 750, easing: "cubic-bezier(.86, 0, .2, 1)", composite: "add" });
  }
}
function browse(on) {
  browsing = on && Boolean(lyrics?.synced);
  $("lyrics-resume").classList.toggle("on", browsing);
  if (!browsing) glided = glided && document.createElement("p"); // glide to the line again
}
for (const type of ["wheel", "touchmove"]) $("lyrics").addEventListener(type, () => browse(true), { passive: true });
$("lyrics").addEventListener("keydown", (event) => /^(Arrow(Up|Down)|Page(Up|Down)|Home|End| )$/.test(event.key) && browse(true));
$("lyrics-resume").addEventListener("click", () => browse(false));
// A click on a line plays from it.
$("lyrics").addEventListener("click", (event) => {
  const line = lyrics?.synced && lyrics.lines[[...$("lyrics").children].indexOf(event.target.closest("#lyrics > p"))];
  if (!line || line.time === null || String(getSelection())) return;
  browse(false);
  send("seek", { position: Math.max(0, line.time + (lyrics.offset || 0)) });
});

// The line being sung has each letter by itself: they light one after the other, float up as they
// do and settle, and the word gives a small sideways pop (karaoke.rs: letter_waves, letter_float,
// wobble and lit_gradient, with preset.rs's numbers). Only scripts whose letters stand alone.
const ALONE = /^[\p{Script=Latin}\p{Script=Cyrillic}\p{Script=Greek}\p{Script=Han}\p{Script=Hiragana}\p{Script=Katakana}\p{Script=Hangul}\p{Script=Common}]{1,20}$/u;
let split = []; // the words now in letters
function splitLetters(line) {
  for (const { span } of split) span.replaceChildren(span.dataset.word);
  split = [];
  if (!line || still()) return;
  for (const span of line.querySelectorAll("[data-start]")) {
    const { word, start, end } = span.dataset;
    if (!ALONE.test(word)) continue;
    const letters = [...word].map((letter) => node("i", "", letter));
    const [n, long] = [letters.length, end - start > 1.5];
    const [lead, sweep] = [(end - start) * 0.1, (end - start) * 1.6];
    const within = (v) => Math.max(0, Math.min(sweep, v));
    const waves = letters.map((letter, i) => {
      const from = within((sweep * (i / n + 0.1)) / 1.6), to = within((sweep * ((i + 1) / n + 0.2)) / 1.6);
      const touched = from - lead, lit = touched + Math.max(0.001, to - from);
      const [delay, secs] = lit - 0.36 > touched ? [touched, (lit - touched) / 0.4] : [lit - 0.36, 0.9];
      const wave = letter.animate([
        { transform: "none", easing: "cubic-bezier(.42, 0, .58, 1)" },
        { transform: "translateY(-.05em) scale(" + (long ? 1.11 : 1) + ")", offset: 0.4, easing: "cubic-bezier(0, 0, .58, 1)" },
        { transform: "translateY(-.02em)" },
      ], { duration: secs * 1000, fill: "both" });
      wave.pause();
      return { wave, delay };
    });
    const pop = span.animate([{ transform: "none" }, { transform: "translateX(.05em) scaleX(1.025)", offset: 0.125, easing: "cubic-bezier(.42, 0, .58, 1)" }, { transform: "none", offset: 0.75 }, { transform: "none" }], { duration: 1000, easing: "ease" });
    pop.pause();
    span.replaceChildren(...letters);
    split.push({ span, letters, waves, pop, start: Number(start), secs: end - start, at: null });
  }
}
function lightLetters(at) {
  for (const word of split) {
    const { span, letters, waves, pop, start, secs } = word;
    // From before its start until its last letter and its glow have settled.
    const e = Math.max(-0.1, Math.min(at - start, secs * 1.6 + 2));
    if (e === word.at) continue;
    word.at = e;
    const n = letters.length;
    const lit = e < 0 ? -0.2 : -0.2 + 1.6 * Math.max(0, Math.min(1, (e + secs * 0.1) / Math.max(0.05, secs * 1.6)));
    letters.forEach((letter, i) => {
      const [a, b] = [lit * n - i, (lit + 0.1) * n - i];
      const key = b <= 0 ? "0" : a >= 1 ? "1" : a.toFixed(3);
      if (letter.key !== key) {
        letter.key = key;
        letter.style.setProperty("--a", Math.max(-1, a).toFixed(3));
        letter.style.setProperty("--b", b.toFixed(3));
      }
      waves[i].wave.currentTime = Math.max(0, (e - waves[i].delay) * 1000);
    });
    pop.currentTime = Math.max(0, Math.min(1000, e * 1000));
    const gone = Math.max(0, Math.min(1, e / Math.max(1.2, secs * 1.2)));
    span.style.setProperty("--glow", e <= 0 ? "0" : ((1 - gone) * (1 - gone) * Math.min(1, e / Math.max(0.1, secs))).toFixed(2));
  }
}

// Each frame, carried on from the last poll: the sweep fills every word over its own length.
let swept = null;
function sweep() {
  requestAnimationFrame(sweep);
  // Paused, once for each answer: it may have been moved.
  if (!lyrics?.synced || $("lyrics").hidden || !state || (!state.playing && swept === state)) return;
  swept = state;
  const position = state.position + (state.playing ? Math.min(1.5, (performance.now() - heard) / 1000) : 0);
  markLine(position);
  // Shown a little ahead, as in the app: the eye is slower than the ear (karaoke.rs).
  const at = position - (lyrics.offset || 0) + 0.15;
  lightLetters(at);
  for (const span of $("lyrics").querySelectorAll(".now [data-start]")) {
    if (split.some((word) => word.span === span)) continue;
    const { start, end } = span.dataset;
    const done = Math.max(0, Math.min(1, (at - start) / Math.max(0.05, end - start)));
    span.style.setProperty("--sung", done.toFixed(3));
  }
}
requestAnimationFrame(sweep);

async function follow() {
  const id = state?.track?.id;
  if (!id) return;
  const rev = state.lyrics_rev;
  if (lyrics?.id !== id || lyrics.rev !== rev) {
    const again = lyrics?.id === id;
    const mine = (lyrics = { id, rev, synced: false, lines: again ? lyrics.lines : [], offset: 0 });
    if (!again) {
      browse(false);
      glided = null;
      $("lyrics").replaceChildren(node("p", "", "Loading…"));
      lyricTools({});
    }
    let data = null;
    let failed = "No lyrics for this song.";
    try {
      data = await api("lyrics");
    } catch (error) {
      failed = error.message;
    }
    if (lyrics !== mine) return;
    if (data && data.id !== id) {
      lyrics = null; // the player moved on; ask again at the next poll
      return;
    }
    if (data) Object.assign(mine, data);
    lyricTools(mine);
    $("lyrics").replaceChildren(...(mine.lines.length ? mine.lines.map(lyricLine) : [node("p", "", failed)]));
    $("lyrics").classList.toggle("synced", mine.synced);
    $("lyrics").classList.toggle("none", !mine.lines.length);
    if (!again) $("lyrics").scrollTop = 0;
  }
  if (lyrics.synced) markLine(state.position);
}

// HDMI came or went: a list of outputs on screen follows.
function hdmiChanged() {
  if (outputsOpen()) openOutputs(true);
  if (!$("v-settings").hidden) outputs(undefined, true);
}
async function outputs(change, force) {
  try {
    const data = await api("outputs", change);
    // Left alone while its list is open.
    if (force || document.activeElement !== $("output")) {
      $("output").replaceChildren(...data.list.map((o) => new Option(o.kind === "local" ? outputName(o) : o.name + " (" + o.kind + ")", o.key, false, o.key === data.current)));
      if (data.current && !data.list.some((o) => o.key === data.current)) $("output").append(new Option(data.state === "unplugged" ? "HDMI (unplugged)" : "Saved speaker (not found yet)", data.current, true, true));
    }
    barOutput(data);
    $("output-state").textContent = data.state === "connecting" ? "Connecting…" : ["failed", "unplugged"].includes(data.state) ? data.error : "";
    $("speaker-search").checked = data.search;
    $("remote-on").checked = data.remote;
  } catch (error) {
    say(error.message, 8000);
  }
}

// Speakers answer a few seconds after the search starts.
setInterval(() => {
  if (!document.hidden && !$("v-settings").hidden) {
    outputs();
    if (!$("fm-link").hidden || !$("dc-link").hidden) account();
  }
}, 4000);

function view(name) {
  stopPicking();
  $("queue").classList.remove("settled"); // navigating plays the cascade again
  if (name !== "page") {
    tab = name;
    pages = [];
    loads++;
  }
  // Settings is a sheet: on a wide screen the page under it stays, out of reach.
  const sheet = name === "settings" && !phone.matches;
  for (const section of document.querySelectorAll("main > section")) {
    const mine = section.id === "v-" + name;
    section.hidden = !mine && !(sheet && !section.hidden && section.id !== "v-settings");
    section.inert = sheet && !mine;
  }
  // A page of its own lights none of them, but the ones that go on from Home and Explore.
  const { kind } = pages.at(-1) || {};
  const lit = !kind || phone.matches ? tab : { listenagain: "home", newreleases: "explore", mood: "explore" }[kind] || "";
  for (const button of document.querySelectorAll("[data-view]")) button.toggleAttribute("aria-current", button.dataset.view === lit);
  asks();
  scrollTo(0, 0);
  $("v-" + name).scrollTop = 0;
}

function select(name) {
  view(name);
  say("");
  if (name === "home" || name === "explore") feed(name);
  if (name === "library") library();
  if (name === "local") local();
  if (name === "search" && phone.matches && !$("results").childElementCount && !$("results-all").childElementCount) drawSuggestions(recent(), "");
  if (name === "transfer") {
    shownTransfer = "";
    transfer();
  }
  if (name === "settings") {
    $("set-q").value = "";
    category();
    loadSettings();
    remembered();
    account();
    spotifyAccount();
  }
}

for (const button of document.querySelectorAll("[data-view]")) {
  button.addEventListener("click", () => {
    // A phone's Settings tab, pressed inside a category, goes back to the list.
    if (button.dataset.view === "settings" && tab === "settings" && history.state?.deep) return history.back();
    const moved = button.dataset.view !== tab || pages.length > 0;
    select(button.dataset.view);
    if (moved) remember();
  });
}
for (const button of document.querySelectorAll("[data-send]")) {
  button.addEventListener("click", () => send(button.dataset.send, {}));
}
for (const button of document.querySelectorAll("[data-rate]")) {
  button.addEventListener("click", () => rate(state.track.id, ratings.get(state.track.id) === button.dataset.rate ? "none" : button.dataset.rate));
}
for (const button of document.querySelectorAll(".play-toggle")) {
  button.addEventListener("click", togglePlay);
}

async function search() {
  const words = $("q").value.trim();
  if (!words) return;
  $("q").blur();
  remember_search(words);
  if ($("v-search").hidden) {
    select("search");
    remember();
  }
  // Other words start from all they find; a phone's filter stays, as it is in view.
  if (words !== searched && !phone.matches) markFilter("all");
  searched = words;
  const asked = filter;
  const mine = ++searches;
  $("results").replaceChildren(...skeletons());
  $("results-all").replaceChildren();
  say("");
  try {
    const data = await api("search?q=" + encodeURIComponent(words) + "&filter=" + filter);
    if (mine !== searches) return;
    const all = "top" in data;
    const rows = all ? searchAll(data) : data.tracks ? songRows(data.tracks) : itemRows(data.items);
    say(rows.length ? "" : "Nothing found.", 0);
    $("results").replaceChildren(...(all ? [] : rows));
    $("results-all").replaceChildren(...(all ? rows : rows.length ? [foundHead(document.querySelector('[data-filter="' + asked + '"]').textContent, data.tracks, true)] : []));
  } catch (error) {
    if (mine !== searches) return;
    $("results").replaceChildren();
    $("results-all").replaceChildren(failed(error, search));
  }
}

$("search").addEventListener("submit", (event) => {
  event.preventDefault();
  search();
});
let searched = "";
function markFilter(name) {
  filter = name;
  for (const chip of document.querySelectorAll("[data-filter]")) chip.setAttribute("aria-pressed", String(chip.dataset.filter === name));
}
// Of the words searched for, whatever stands in the box by now.
function setFilter(name) {
  markFilter(name);
  if (searched) $("q").value = searched;
  search();
}
for (const chip of document.querySelectorAll("[data-filter]")) chip.addEventListener("click", () => setFilter(chip.dataset.filter));
// Under the search box: what was searched before while it is empty, the Pi's suggestions
// while typing. The searches are kept on this device only.
const recent = () => JSON.parse(localStorage.getItem("recent-searches") || "[]");
function remember_search(words) {
  localStorage.setItem("recent-searches", JSON.stringify([words, ...recent().filter((w) => w !== words)].slice(0, 8)));
}
function drawSuggestions(list, words, hits = []) {
  const box = $("sug");
  box.replaceChildren();
  if (!words && list.length) {
    const head = node("div", "sug-head", "Recent searches");
    const clear = node("button", "", "Clear");
    clear.type = "button";
    clear.addEventListener("click", () => {
      localStorage.removeItem("recent-searches");
      drawSuggestions([], "");
    });
    head.append(clear);
    box.append(head);
  }
  // As YouTube Music: two searches, then the songs and albums it finds, then the rest.
  const terms = list.map((text) => suggestion(text, words));
  const found = hits.length ? node("ul", "songs") : null;
  if (found) found.append(...itemRows(hits));
  box.append(...terms.slice(0, 2), ...(found ? [found] : []), ...terms.slice(2));
  const open = Boolean(box.childElementCount);
  box.hidden = !open;
  $("v-search").classList.toggle("suggesting", open);
  $("search").classList.toggle("suggesting", open);
}
// The part already typed stands out, what the search adds is quieter (src/ui/shell.rs); the arrow puts it in the box.
function suggestion(text, typed) {
  const row = node("div", "sug-row");
  const button = node("button", "");
  button.type = "button";
  if (typed) button.insertAdjacentHTML("afterbegin", '<svg viewBox="0 0 24 24" aria-hidden="true"><use href="#i-search"/></svg>');
  else button.prepend(icon(HISTORY));
  const start = typed && text.toLowerCase().startsWith(typed.toLowerCase()) ? typed.length : 0;
  const label = node("span", "");
  label.append(node("b", "", text.slice(0, start)), text.slice(start));
  button.append(label);
  button.addEventListener("click", () => {
    $("q").value = text;
    clearMark();
    search();
  });
  const fill = node("button", "sug-fill");
  fill.type = "button";
  fill.setAttribute("aria-label", "Put " + text + " in the search box");
  fill.innerHTML = '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M5 15h2V8.41L18.59 20 20 18.59 8.41 7H15V5H5z"/></svg>';
  fill.addEventListener("click", () => {
    $("q").value = text + " ";
    clearMark();
    $("q").focus();
    suggest();
  });
  row.append(button, fill);
  return row;
}
let typing;
async function suggest() {
  clearTimeout(typing);
  const words = $("q").value.trim();
  if (!words) return drawSuggestions(recent(), "");
  typing = setTimeout(async () => {
    try {
      const { suggestions, hits } = await api("suggest?q=" + encodeURIComponent(words));
      if (words === $("q").value.trim() && document.activeElement === $("q")) drawSuggestions(suggestions.slice(0, 8), words, hits);
    } catch {
      // Suggestions are a convenience: typing and searching still work without them.
    }
  }, 250);
}
// The browser's own clear mark and list arrow are hidden; this one is ours.
const clearMark = () => ($("q-clear").hidden = !$("q").value);
$("q").addEventListener("input", () => {
  clearMark();
  suggest();
});
$("q").addEventListener("focus", () => {
  clearMark();
  suggest();
});
$("q-clear").addEventListener("click", () => {
  $("q").value = "";
  clearMark();
  $("q").focus();
});
// A tap on a suggestion must not take the focus off the box first.
$("sug").addEventListener("pointerdown", (event) => event.preventDefault());
$("q").addEventListener("blur", () => setTimeout(() => {
  $("sug").hidden = true;
  $("v-search").classList.remove("suggesting");
  $("search").classList.remove("suggesting");
}, 120));
$("q-back").addEventListener("click", () => $("q").blur());
$("q").addEventListener("keydown", (event) => event.key === "Escape" && $("q").blur());

for (const box of document.querySelectorAll("[data-setting]")) {
  box.addEventListener("change", async () => {
    try {
      say("");
      const value = box.type === "checkbox" ? box.checked : Number(box.value);
      applySettings(await api("settings", { [box.dataset.setting]: value }));
    } catch (error) {
      applySettings(settings);
      say(error.message, 8000);
    }
  });
}

// "Remember for this song": one switch, in the equalizer and with the speed, as both are remembered
// together. While such a song plays the settings are its own (src/ui/song_sound.rs).
let soundRev;
function ownSound() {
  const own = state.song_sound;
  for (const line of document.querySelectorAll("[data-own]")) {
    line.closest("label").hidden = !own;
    line.checked = Boolean(own?.on);
    line.disabled = !state.track;
    line.previousElementSibling.lastElementChild.textContent = state.track?.title || "";
  }
  if (!own || own.rev === soundRev) return;
  const first = soundRev === undefined;
  soundRev = own.rev;
  if (first) return;
  loadSettings();
  if (!$("v-settings").hidden) remembered();
}
for (const box of document.querySelectorAll("[data-own]")) {
  box.addEventListener("change", async () => {
    await send("song_sound", { on: box.checked });
    ownSound();
    remembered();
  });
}
let allRemembered = false;
async function remembered(path = "song_sounds", body) {
  if (!state?.song_sound) return;
  let songs;
  try {
    ({ songs } = await api(path, body));
  } catch (error) {
    return say(error.message, 8000);
  }
  for (const part of document.querySelectorAll(".remembered")) part.hidden = !songs.length;
  const line = (name, about, ...buttons) => {
    const el = node("div", "set-line");
    const words = node("span");
    words.append(node("b", "", name), ...(about ? [node("small", "", about)] : []));
    el.append(words, ...buttons.map(([label, spoken, run]) => {
      const button = node("button", "pill quiet", label);
      button.type = "button";
      button.setAttribute("aria-label", spoken);
      button.addEventListener("click", run);
      return button;
    }));
    return el;
  };
  $("remembered").replaceChildren(...songs.slice(0, allRemembered ? songs.length : 8).map((song) => line(song.title, [song.artist, song.about].filter(Boolean).join(" · "), ["Forget", "Forget " + song.title, () => remembered("song_sound/forget", { id: song.id })])),
    ...(songs.length > 1 ? [line(songs.length + " songs", "", ["Forget all", "Forget all remembered songs", async () => {
      if (await ask("Forget the sound of all " + songs.length + " songs?", "Forget all")) remembered("song_sound/forget", { all: true });
    }], ...(songs.length > 8 && !allRemembered ? [["Show all", "Show all remembered songs", () => {
      allRemembered = true;
      remembered();
    }]] : []))] : []));
  findSettings(); // an empty card was left out as one without a match
}

async function setSound(change) {
  try {
    say("");
    applySettings(await api("settings", change));
  } catch (error) {
    say(error.message, 8000);
  }
}
$("preset").addEventListener("change", () => {
  if ($("preset").value) setSound({ preset: $("preset").value, equalizer: true });
});
// The curve the sliders make, in dB by frequency (response in src/audio/eq.rs, at 48 kHz).
const BANDS = Array.from({ length: 10 }, (_, i) => 31.25 * 2 ** i);
function response(sliders) {
  const phi = (f) => 4 * Math.sin(Math.PI * f / 48000) ** 2;
  // The peaking filter for a band at a gain, and its power at a frequency (RBJ's cookbook).
  const design = (i, db) => {
    const a = 10 ** (db / 40), w0 = 2 * Math.PI * BANDS[i] / 48000, sin = Math.sin(w0), cos = Math.cos(w0);
    const alpha = sin * Math.sinh(Math.asinh(0.5) * w0 / sin), a0 = 1 + alpha / a;
    return [(1 + alpha * a) / a0, -2 * cos / a0, (1 - alpha * a) / a0, (1 - alpha / a) / a0];
  };
  const half = (p, b0, b1, b2) => (b0 + b1 + b2) ** 2 - p * (b0 * b1 + b1 * b2 + 4 * b0 * b2) + p * p * b0 * b2;
  const power = ([b0, b1, b2, a2], p) => half(p, b0, b1, b2) / half(p, 1, b1, a2);
  // Neighbors spill into each other: gains of their own, so that the curve meets every slider.
  let gains = sliders.map(() => 0);
  if (sliders.some(Boolean)) {
    let at = sliders.map(() => 17);
    for (let turn = 0; turn < 3; turn++) {
      const a = BANDS.map(() => Array(10).fill(0)), b = Array(10).fill(0);
      const bands = BANDS.map((_, m) => design(m, at[m]));
      for (let k = 0; k < 19; k++) {
        const i = k >> 1, j = (k + 1) >> 1, want = (sliders[i] + sliders[j]) / 2, weight = k % 2 ? 1 : 30;
        const row = bands.map((band, m) => 10 * Math.log10(power(band, phi(Math.sqrt(BANDS[i] * BANDS[j])))) / at[m]);
        for (let r = 0; r < 10; r++) {
          b[r] += weight * row[r] * want;
          for (let c = 0; c < 10; c++) a[r][c] += weight * row[r] * row[c];
        }
      }
      // a x = b, by elimination.
      for (let c = 0; c < 10; c++) {
        const p = a.reduce((best, row, r) => (r > c && Math.abs(row[c]) > Math.abs(a[best][c]) ? r : best), c);
        [a[c], a[p], b[c], b[p]] = [a[p], a[c], b[p], b[c]];
        for (let r = c + 1; r < 10; r++) {
          const k = a[r][c] / a[c][c];
          for (let m = c; m < 10; m++) a[r][m] -= k * a[c][m];
          b[r] -= k * b[c];
        }
      }
      const x = Array(10).fill(0);
      for (let c = 9; c >= 0; c--) x[c] = (b[c] - x.reduce((sum, v, m) => (m > c ? sum + v * a[c][m] : sum), 0)) / a[c][c];
      gains = x.map((v) => Math.max(-36, Math.min(36, v)));
      at = x.map((v) => Math.max(1, Math.min(36, Math.abs(v))));
    }
  }
  const bands = gains.map((gain, i) => design(i, gain));
  return (f) => 10 * Math.log10(bands.reduce((all, band) => all * power(band, phi(f)), 1));
}
function drawCurve() {
  const sliders = [...document.querySelectorAll("[data-band]")];
  const at = response(sliders.map((slider) => Number(slider.value)));
  $("eq-curve").firstElementChild.setAttribute("d", "M" + Array.from({ length: 181 }, (_, k) => (k / 20 + 0.5).toFixed(2) + " " + (12 - at(BANDS[0] * 2 ** (k / 20))).toFixed(2)).join("L"));
  for (const slider of sliders) slider.closest("label").dataset.db = readout("band", slider.value) + " dB";
}
for (const slider of document.querySelectorAll("[data-band]")) {
  slider.addEventListener("input", drawCurve);
  slider.addEventListener("dblclick", () => {
    slider.value = 0;
    slider.dispatchEvent(new Event("input", { bubbles: true }));
    slider.dispatchEvent(new Event("change", { bubbles: true }));
  });
  slider.addEventListener("change", () => {
    setSound({ eq: settings.eq.map((gain, i) => (i === Number(slider.dataset.band) ? Number(slider.value) : gain)), equalizer: true });
  });
}

$("history").addEventListener("click", () => open("history", "", "History"));
$("downloads").addEventListener("click", () => open("downloads", "", "Downloads"));
$("lb-form").addEventListener("submit", async (event) => {
  event.preventDefault();
  say("Connecting…");
  try {
    await api("listenbrainz", { token: $("lb-token").value, server: $("lb-server").value });
    $("lb-token").value = "";
    say("");
    account();
  } catch (error) {
    say(error.message, 8000);
  }
});
$("lb-disconnect").addEventListener("click", async () => {
  if (await send("listenbrainz", { disconnect: true })) account();
});
// The songs of the user's own folders. A tap finds the same song on YouTube Music and plays
// it; the FLAC source (Audio sources) then gives the sound.
let localTracks = null;
async function local() {
  try {
    showLocal(await api("local"));
  } catch (error) {
    say(error.message, 8000);
  }
}
function showLocal({ tracks, roots, free }) {
  localTracks = tracks;
  const space = free == null ? "" : " " + (free / 1e9).toFixed(1) + " GB free on the Pi.";
  $("local-note").textContent = !roots.length
    ? "No music folder yet. Make a folder named hires in the Pi’s home folder and restart the player."
    : (tracks.length ? tracks.length + (tracks.length === 1 ? " song in " : " songs in ") : "No songs yet in ") + roots.join(" and ") + "." + space;
  $("local-add").hidden = !roots.length;
  $("local-root-box").hidden = roots.length < 2;
  const picked = $("local-root").value;
  $("local-root").replaceChildren(...roots.map((r, i) => new Option(r, i)));
  if (roots[picked]) $("local-root").value = picked;
  drawLocal();
}

// Files from this device, one after the other, in parts under 1 MB: what nginx and the tunnel
// let through whatever their settings.
const PART = 900 * 1024;
let uploading = null;
// `toAccount`: to the account's uploads on YouTube Music, through the Pi, in place of My files.
async function addLocal(files, toAccount = false) {
  const all = [...files];
  const list = all.filter((f) => (toAccount ? /\.(mp3|m4a|flac|ogg|wma)$/i : /\.flac$/i).test(f.name) && !f.name.startsWith("."));
  if (!list.length) return all.length ? say(toAccount ? "YouTube Music only takes MP3, M4A, FLAC, OGG and WMA files" : "There are no FLAC files in there.", 8000) : undefined;
  if (uploading) return say("Wait for the files that are still being added.", 8000);
  const stop = (uploading = new AbortController());
  const total = list.reduce((sum, f) => sum + f.size, 0);
  const root = $("local-root").value || 0;
  const failed = [];
  let before = 0, added = 0;
  // Beside what started it, and still there when the page is left and come back to.
  $(toAccount ? "v-library" : "v-local").querySelector(toAccount ? ".lib-head" : ".local-tools").after($("local-job"));
  $("local-job").hidden = false;
  for (const [i, file] of list.entries()) {
    const key = Array.from(crypto.getRandomValues(new Uint8Array(8)), (b) => b.toString(16).padStart(2, "0")).join("");
    $("local-job-text").textContent = (toAccount ? "Uploading " : "Adding ") + (i + 1) + " of " + list.length + ": " + file.name;
    try {
      let offset = 0;
      do {
        const at = new URLSearchParams({ key, name: file.name, root, offset, size: file.size });
        const response = await fetch("/api/" + (toAccount ? "upload?" : "local/add?") + at, { method: "POST", headers: { "X-Requested-With": "aeri", "Content-Type": "application/octet-stream" }, body: file.slice(offset, offset + PART), signal: stop.signal });
        if (response.status === 401) location.href = "/login";
        const data = await response.json().catch(() => ({}));
        if (!response.ok || data.error) throw new Error(data.error || "The upload failed.");
        offset = data.have ?? data.received ?? offset + PART;
        if (data.done) offset = file.size;
        $("local-progress").value = (before + offset) / total;
      } while (offset < file.size);
      added++;
    } catch (error) {
      if (stop.signal.aborted) break;
      failed.push(error.message.includes(file.name) ? error.message : file.name + ": " + error.message);
    }
    before += file.size;
  }
  uploading = null;
  $("local-job").hidden = true;
  $("local-progress").value = 0;
  if (!toAccount) await local();
  else if (added && !$("v-library").hidden && libTab === "uploads") library();
  const sum = toAccount ? (added ? "Uploaded: " + added + ". YouTube Music may take a minute to process the tracks." : "Nothing uploaded.") : added + (added === 1 ? " song added." : " songs added.");
  say((stop.signal.aborted ? "Stopped. " : "") + sum + (failed.length ? " Not added: " + failed.slice(0, 3).join(" ") + (failed.length > 3 ? " And " + (failed.length - 3) + " more." : "") : ""), failed.length ? 15000 : 5000);
}
for (const [button, input] of [["local-files", "local-pick"], ["local-folder", "local-pick-folder"]]) {
  $(button).addEventListener("click", () => $(input).click());
  $(input).addEventListener("change", () => {
    addLocal($(input).files);
    $(input).value = "";
  });
}
$("local-stop").addEventListener("click", () => uploading?.abort());
addEventListener("beforeunload", (event) => uploading && event.preventDefault());
// Files dropped anywhere on the page: into My files there, else into the account's uploads.
const holdsFiles = (event) => event.dataTransfer?.types.includes("Files");
addEventListener("dragover", (event) => holdsFiles(event) && event.preventDefault());
addEventListener("drop", (event) => {
  if (!holdsFiles(event)) return;
  event.preventDefault(); // or the browser would open the file in place of the page
  if (!$("v-local").hidden) addLocal(event.dataTransfer.files);
  else if (state?.uploads) addLocal(event.dataTransfer.files, true);
  else if (state && !state.signed_in) say("Sign in to upload music");
});

async function deleteLocal(tracks, name) {
  $("menu").close();
  if (!(await ask("Delete " + name + " from the Pi? The " + (tracks.length === 1 ? "file is" : tracks.length + " files are") + " gone for good.", "Delete"))) return;
  try {
    showLocal(await api("local/delete", { ids: tracks.map((t) => t.id) }));
    say("Deleted.");
  } catch (error) {
    await local();
    say(error.message, 8000);
  }
}
function localMore(title, folder, label, run) {
  const remove = node("button", "choice", label);
  remove.type = "button";
  remove.addEventListener("click", run);
  const button = node("button", "act");
  button.type = "button";
  button.setAttribute("aria-label", "More for " + title);
  button.append(icon(MORE));
  button.addEventListener("click", () => menu(title, [node("p", "hint", folder), remove]));
  return button;
}
const minutes = (secs) => Math.floor(secs / 60) + ":" + String(secs % 60).padStart(2, "0");
function drawLocal() {
  const words = $("local-q").value.toLowerCase().split(/\s+/).filter(Boolean);
  const albums = new Map();
  for (const t of localTracks) {
    if (words.every((w) => (t.title + " " + t.artist + " " + t.album).toLowerCase().includes(w))) {
      albums.set(t.album, [...(albums.get(t.album) || []), t]);
    }
  }
  $("local").replaceChildren(...[...albums].slice(0, 60).map(([album, list]) => {
    const section = node("section", "local-album");
    const cover = node("img", "local-cover");
    cover.alt = "";
    cover.loading = "lazy";
    cover.src = "/api/local/cover/" + list[0].id;
    const body = node("div", "local-body");
    const first = list[0].artist.split(";")[0].replace(/^\./, "");
    const head = node("div", "local-head");
    head.append(node("h2", "", album), localMore(album, list[0].folder, "Delete album…", () => deleteLocal(list, album)));
    body.append(head, node("p", "local-meta", first + " · " + list.length + (list.length === 1 ? " song" : " songs")));
    const ol = node("ol", "local-songs");
    list.forEach((t, i) => {
      const row = node("button", "local-row");
      row.type = "button";
      row.append(node("span", "n", String(i + 1)), node("span", "t", t.title), node("span", "q", t.quality.replace("FLAC ", "").replace("-bit/", "/").replace(" kHz", "")), node("span", "d", minutes(Number(t.duration))));
      row.addEventListener("click", () => playLocal(t));
      const li = node("li", "");
      li.append(row, localMore(t.title, t.folder, "Delete file…", () => deleteLocal([t], t.title)));
      ol.append(li);
    });
    body.append(ol);
    section.append(cover, body);
    return section;
  }));
}
// A file from My files plays as itself (and the album after it), whether or not YouTube Music has it.
function playLocal(t) {
  play("local-" + t.id);
}
$("local-q").addEventListener("input", () => localTracks && drawLocal());

async function sources(path, body) {
  try {
    const { sources: list } = await api(path, body);
    const ul = $("sources");
    ul.replaceChildren(...list.map((s) => {
      const li = node("li", "set-line");
      const label = node("span", "");
      label.append(node("b", "", s.name), node("small", "", s.host));
      const on = node("input", "");
      on.type = "checkbox";
      on.checked = s.enabled;
      on.setAttribute("aria-label", "Use " + s.name);
      on.addEventListener("change", () => sources("sources", { id: s.id, enabled: on.checked }));
      if (s.id === "local-flac") {
        const files = node("button", "pill quiet", "Manage files");
        files.type = "button";
        files.addEventListener("click", () => {
          // Not the side menu's button: a click there, with this sheet open, only closes the sheet.
          select("local");
          remember();
        });
        li.append(label, files, on);
        return li;
      }
      const test = node("button", "pill quiet", "Test");
      test.type = "button";
      test.addEventListener("click", async () => {
        say("Trying " + s.name + "…");
        say((await send("sources", { id: s.id, test: true })) ? s.name + " answers." : "");
      });
      const remove = node("button", "pill quiet", "Remove");
      remove.type = "button";
      remove.addEventListener("click", () => sources("sources", { id: s.id, remove: true }));
      li.append(label, test, remove, on);
      return li;
    }));
    return true;
  } catch (error) {
    say(error.message, 8000);
    return false;
  }
}
$("source-form").addEventListener("submit", async (event) => {
  event.preventDefault();
  say("Checking…");
  if (await sources("sources", { add: $("source-url").value })) {
    $("source-url").value = "";
    say("Added.");
  }
});
sources("sources");

// Tidal: the Pi shows a link, the listener approves it in any browser, and the Pi waits.
let tidalData = {}, tidalTimer;
async function tidal(body) {
  clearTimeout(tidalTimer);
  try {
    const before = tidalData.signedIn;
    tidalData = await api("tidal", body);
    const waiting = !!tidalData.url;
    if (waiting) {
      const link = node("a", "", "Open Tidal to approve");
      link.href = tidalData.url;
      link.target = "_blank";
      link.rel = "noopener";
      $("tidal-state").replaceChildren(link, " (code " + tidalData.code + ")");
      tidalTimer = setTimeout(tidal, 3000);
    } else {
      $("tidal-state").textContent = tidalData.error || (tidalData.signedIn ? "Signed in. Songs play in lossless FLAC when Tidal has them." : "Play songs in lossless FLAC from your own subscription. Songs Tidal doesn’t have come from YouTube Music.");
    }
    $("tidal-button").textContent = tidalData.signedIn ? "Sign out" : waiting ? "New link" : "Sign in";
    if (before !== undefined && before !== tidalData.signedIn) sources("sources");
  } catch (error) {
    say(error.message, 8000);
  }
}
$("tidal-button").addEventListener("click", () => tidal(tidalData.signedIn ? { logout: true } : { login: true }));
tidal();
$("back").addEventListener("click", () => history.back());
addEventListener("popstate", ({ state: place }) => {
  if (!place) return;
  for (const dialog of document.querySelectorAll("dialog[open]")) dialog.close();
  say("");
  if (!place.pages.length) {
    libTab = place.lib || libTab;
    select(place.tab);
    if (place.tab === "settings") category(place.cat);
    return;
  }
  tab = place.tab;
  pages = place.pages.slice();
  view("page");
  page();
});
$("artists").addEventListener("click", () => open("artist", state.track.artist_id, state.track.artists));
for (const id of ["more", "now-more"]) $(id).addEventListener("click", () => songMenu(state.track, [], true));
for (const rating of ["like", "dislike"]) {
  $(rating).addEventListener("click", () => rate(state.track.id, ratings.get(state.track.id) === rating ? "none" : rating));
}
$("lyrics-toggle").addEventListener("click", () => showLyrics($("lyrics").hidden));
$("lyric-source").addEventListener("change", () => setLyrics({ source: $("lyric-source").value }));
$("lyric-target").addEventListener("change", () => setLyrics({ target: $("lyric-target").value }));
for (const button of document.querySelectorAll("[data-shift]")) {
  button.addEventListener("click", () => setLyrics({ shift: Number(button.dataset.shift) }));
}
$("lyric-offset").addEventListener("click", () => setLyrics({ reset: true }));
for (const name of ["roman", "trans"]) {
  $("lyric-" + name).addEventListener("click", () => setLyrics({ [name]: $("lyric-" + name).getAttribute("aria-pressed") !== "true" }));
}
// The footer's speaker button: the same list as Settings, in the popup menu.
function barOutput(data) {
  const now = data.list.find((o) => o.key === data.current) || data.list[0];
  $("bar-output").title = "Audio output: " + (data.state === "unplugged" ? "HDMI (unplugged)" : outputName(now));
  // Lit, as the app's, while the sound goes to a speaker of the network.
  $("bar-output").classList.toggle("lit", now.kind !== "local" && ["connecting", "playing"].includes(data.state));
}
api("outputs").then(barOutput, () => {});
// The versions of the playing song: YouTube Music's, and files of My files with the same
// title and artist, whatever their length. A file from YouTube plays over only on a click here.
let swapped = null; // { yt, local }: the YouTube song a file took over, to go back to
api("local").then((r) => (localTracks ||= r.tracks), () => {});
function versions() {
  const t = state.track;
  if (!t) return [];
  // In a jam everyone hears YouTube's recording: no other version to pick.
  if (state.jam?.code) return [];
  const text = state.quality?.text ? " · " + state.quality.text : "";
  if (t.id.startsWith("local-")) {
    const list = [{ id: t.id, label: "My FLAC files" + text, active: true }];
    if (swapped?.local === t.id) list.push({ id: swapped.yt, label: "YouTube Music", active: false });
    return list;
  }
  // A source (My files) already took this song: it is the version that plays.
  if (state.quality?.source) return [
    { id: t.id, label: state.quality.source + text, active: true },
    { id: t.id, codec: "opus", label: "YouTube Music \u00b7 Opus", active: false },
    { id: t.id, codec: "aac", label: "YouTube Music \u00b7 AAC", active: false },
  ];
  const plain = (s) => s.toLowerCase().replace(/\(.*?\)|\[.*?\]/g, "").replace(/[^\p{L}\p{N}]+/gu, " ").trim();
  const artist = plain(t.artists.split(",")[0]);
  // Which codec plays decides the row ticked; the other is one tap away (Opus falls back to AAC where a song has none).
  const opus = /opus/i.test(state.quality?.text || "");
  const list = [
    { id: t.id, codec: "opus", label: "YouTube Music · Opus" + (opus ? text.replace(/^ · opus/i, "") : ""), active: opus },
    { id: t.id, codec: "aac", label: "YouTube Music · AAC" + (opus ? "" : text.replace(/^ · aac/i, "")), active: !opus },
  ];
  for (const l of localTracks || []) {
    if (!plain(t.title) || plain(l.title) !== plain(t.title) || !plain(l.artist.replace(/;/g, " ").replace(/(^| )\./g, "$1")).includes(artist)) continue;
    list.push({ id: "local-" + l.id, yt: t.id, label: "My FLAC files · " + l.quality.replace("-bit/", "-bit · ") + " (" + clock(Number(l.duration)) + ", YouTube " + clock(state.duration) + ")", active: false });
  }
  return list;
}
for (const badge of [$("mini-quality"), $("now-quality")]) badge.addEventListener("click", (event) => {
  const list = versions();
  const is = state.track?.id; // another song may start while the menu is open
  if (list.length < 2) return;
  event.stopPropagation();
  menu("Audio quality", list.map((v) => {
    const button = node("button", "choice", v.label);
    button.type = "button";
    button.setAttribute("aria-pressed", String(v.active));
    button.addEventListener("click", async () => {
      $("menu").close();
      if (v.active) return;
      if (await send("swap", { id: v.id, is, position: state.position, codec: v.codec })) swapped = v.yt ? { yt: v.yt, local: v.id } : swapped?.yt === v.id ? null : swapped;
    });
    return button;
  }));
});
for (const button of [$("bar-output"), $("now-output")]) button.addEventListener("click", openOutputs);
const outputsOpen = () => $("menu").open && $("menu-title").textContent === "Audio output";
const outputName = (o) => (o.key ? o.name : "System default");
const outputIcon = () => $("bar-output").querySelector("svg").cloneNode(true);
function lucide(paths) {
  const svg = icon("");
  svg.classList.add("lucide");
  svg.replaceChildren(...paths.flatMap((path) => [...icon(path).children]));
  return svg;
}
let drawnOutputs = "";
let looking = 0; // since when speakers are looked for: they answer in seconds
// Speakers turn up, connect and go while the list is open.
async function watchOutputs() {
  await new Promise((resolve) => setTimeout(resolve, 2500));
  if (!outputsOpen()) return void (watching = false);
  const data = await api("outputs").catch(() => null);
  const over = performance.now() - looking > 8000 && [...$("menu-items").children].some((el) => el.textContent.startsWith("Looking for"));
  if (data && outputsOpen() && (over || JSON.stringify(data) !== drawnOutputs)) await openOutputs(true);
  watchOutputs();
}
let watching = false;
let outputAsks = 0;
async function openOutputs(again) {
  const ask = ++outputAsks;
  if (again !== true) looking = performance.now();
  try {
    const data = await api("outputs");
    // Closed meanwhile, or asked again since: an output picked in between isn't in this answer.
    if (again === true && (ask !== outputAsks || !outputsOpen())) return;
    barOutput(data);
    // Its rows as they were drawn: a look at the network that finds nothing new leaves them alone.
    drawnOutputs = JSON.stringify(data);
    const focused = again === true && document.activeElement?.dataset.key;
    const doing = { connecting: "Connecting…", playing: "Playing" }[data.state] || data.error || "";
    const rows = (list) => list.map((o) => {
      const local = o.kind === "local";
      const button = node("button", "choice out");
      button.type = "button";
      button.dataset.key = o.key;
      const words = node("span", "", outputName(o));
      if (!local) words.append(node("small", "", o.key === data.current && doing ? doing : o.kind));
      button.append(outputIcon(), words);
      button.setAttribute("aria-pressed", String(o.key === data.current));
      button.addEventListener("click", async () => {
        // A sound card plays at once; a speaker takes a while, seen here.
        if (local) $("menu").close();
        $("bar-output").title = "Audio output: " + outputName(o);
        await outputs({ output: o.key });
        if (!local) openOutputs(true);
      });
      return button;
    });
    const search = node("button", "choice net", "");
    search.type = "button";
    search.dataset.key = "search";
    search.setAttribute("role", "switch");
    search.setAttribute("aria-checked", String(data.search));
    search.append(lucide(["M5 17H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h16a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2h-1", "m12 15 5 6H7Z"]), node("span", "", "Find speakers on your network"), node("span", "bp-switch", ""));
    search.addEventListener("click", async () => {
      search.setAttribute("aria-checked", String(!data.search));
      looking = performance.now();
      await outputs({ search: !data.search });
      openOutputs(true);
    });
    const speakers = data.list.filter((o) => o.kind !== "local");
    const wait = performance.now() - looking < 8000;
    const note = !data.search ? "" : wait ? (speakers.length ? "Looking for more…" : "Looking for speakers…") : speakers.length ? "" : "No speakers found";
    const items = [node("p", "caption", "This Pi"), ...rows(data.list.filter((o) => o.kind === "local")), node("hr", ""), node("p", "caption", "On your network"), search, ...rows(speakers), ...(note ? [node("p", "hint", note)] : [])];
    // Bit-perfect: everything that changes the samples off (and the song plays straight to a USB DAC).
    const neutral = { crossfeed: 0, mono: false, balance: 0, equalizer: false, reverb: 0, bass: 0, normalize: false, speed: 1, pitch: 0 };
    const exact = Object.entries(neutral).every(([k, v]) => settings[k] === v);
    const bit = node("button", "choice bit", "");
    bit.type = "button";
    bit.setAttribute("role", "switch");
    bit.setAttribute("aria-checked", String(exact));
    const text = node("span", "bit-text", "");
    text.append(node("b", "", "Bit-perfect"), node("small", "", "Crossfeed, equalizer, reverb, bass boost, speed and normalization off, so the DAC gets the file's own samples. Switch off to get your settings back."));
    bit.append(text, node("span", "bp-switch", ""));
    bit.addEventListener("click", async () => {
      // Stays open: the switch slides at once, and moves back if the Pi says no.
      const was = bit.getAttribute("aria-checked") === "true";
      bit.setAttribute("aria-checked", String(!was));
      bit.disabled = true;
      let change = neutral;
      if (was) {
        let before = {};
        try { before = JSON.parse(localStorage.getItem("bit-perfect-before") || "{}"); } catch {}
        change = Object.fromEntries(Object.keys(neutral).filter((k) => k in before).map((k) => [k, before[k]]));
      } else {
        localStorage.setItem("bit-perfect-before", JSON.stringify(Object.fromEntries(Object.keys(neutral).map((k) => [k, settings[k]]))));
      }
      try {
        applySettings(await api("settings", change));
      } catch (error) {
        bit.setAttribute("aria-checked", String(was));
        say(error.message, 8000);
      }
      bit.disabled = false;
      bit.focus();
    });
    items.push(bit);
    if (data.state === "unplugged") items.unshift(node("p", "hint", data.error));
    menu("Audio output", items);
    if (focused !== undefined && focused !== false) [...$("menu-items").children].find((el) => el.dataset.key === focused)?.focus();
    if (!watching) {
      watching = true;
      watchOutputs();
    }
    // Above the player bar, its right edge on the button: the bar stays in view.
    const box = $("bar-output").getBoundingClientRect(), pop = $("menu");
    if (!phone.matches) {
      pop.style.top = Math.max(8, box.top - pop.offsetHeight - 8) + "px";
      pop.style.left = Math.max(8, Math.min(box.right - pop.offsetWidth, innerWidth - pop.offsetWidth - 8)) + "px";
    }
  } catch (error) {
    say(error.message, 8000);
  }
}
$("output").addEventListener("change", () => outputs({ output: $("output").value }));
$("speaker-search").addEventListener("change", () => outputs({ search: $("speaker-search").checked }));
// This Pi as a speaker of the network (Shairport): off by default, the card is the player's.
async function netSpeaker(change) {
  const box = $("net-speaker");
  box.disabled = true;
  try {
    box.checked = (await api("speaker", change)).on;
  } catch (error) {
    box.checked = change ? !change.on : false;
    say(error.message, 8000);
  }
  box.disabled = false;
}
$("net-speaker").addEventListener("change", () => netSpeaker({ on: $("net-speaker").checked }));
netSpeaker();
$("remote-on").addEventListener("change", () => outputs({ remote: $("remote-on").checked }));
$("fm-connect").addEventListener("click", async () => {
  say("Asking Last.fm…");
  try {
    const { url } = await api("lastfm", { connect: true });
    $("fm-link").firstElementChild.href = url;
    $("fm-link").hidden = false;
    say("");
  } catch (error) {
    say(error.message, 8000);
  }
});
$("fm-disconnect").addEventListener("click", async () => {
  if (await send("lastfm", { disconnect: true })) account();
});
async function discord(body) {
  say("");
  try {
    await api("discord", body);
  } catch (error) {
    say(error.message, 8000);
  }
  account();
}
$("dc-connect").addEventListener("click", () => discord({ connect: true }));
$("dc-disconnect").addEventListener("click", () => discord({ disconnect: true }));
for (const input of document.querySelectorAll("[data-discord]")) input.addEventListener("change", () => discord({ [input.dataset.discord]: input.checked }));
// A phone's sheet follows the finger down and closes past 80px.
let pull = null;
$("menu").addEventListener("touchstart", (event) => {
  const { clientX: x, clientY: y } = event.touches[0];
  pull = phone.matches && !$("menu").scrollTop && !event.target.closest("input, textarea, select") ? { x, y, by: 0 } : null;
}, { passive: true });
$("menu").addEventListener("touchmove", (event) => {
  if (!pull) return;
  const x = event.touches[0].clientX - pull.x;
  const y = event.touches[0].clientY - pull.y;
  if (!pull.by && (y <= 0 || Math.abs(x) > y)) return void (pull = null); // a scroll or a swipe along a row
  pull.by = Math.max(1, y);
  $("menu").style.transition = "none";
  $("menu").style.transform = "translateY(" + pull.by + "px)";
}, { passive: true });
for (const type of ["touchend", "touchcancel"]) {
  $("menu").addEventListener(type, () => {
    if (!pull?.by) return;
    $("menu").style.transition = $("menu").style.transform = "";
    if (type === "touchend" && pull.by > 80) $("menu").close();
    pull = null;
  });
}

// A tap beside a popup closes it: on a phone there is no Escape key.
for (const dialog of document.querySelectorAll("dialog")) {
  let beside = false;
  const outside = (event) => {
    const box = dialog.getBoundingClientRect();
    return event.target === dialog && (event.clientX < box.left || event.clientX > box.right || event.clientY < box.top || event.clientY > box.bottom);
  };
  // Pressed outside too, so a slider dragged out of the popup doesn't close it.
  dialog.addEventListener("pointerdown", (event) => (beside = outside(event)));
  dialog.addEventListener("click", (event) => {
    if (beside && outside(event)) dialog.close();
  });
}
$("signin").addEventListener("submit", async (event) => {
  event.preventDefault();
  const cookie = $("cookie").value.trim();
  if (!cookie) return;
  say("Signing in…");
  try {
    await api("signin", { cookie });
    $("cookie").value = "";
    signedIn = true;
    library();
  } catch (error) {
    say(error.message, 8000);
  }
});
$("signout").addEventListener("click", async () => {
  if (await send("signout", {})) {
    $("playlists").replaceChildren();
    // The sign-out reaches the core a moment later.
    setTimeout(account, 1000);
  }
});
$("bar-more").addEventListener("click", () => songMenu(state.track, [], true));
$("go-back").addEventListener("click", () => history.back());
$("go-forward").addEventListener("click", () => history.forward());
$("reload").addEventListener("click", () => {
  again = null;
  if (pages.length) return page();
  if (tab === "search") return search();
  if (tab === "home" || tab === "explore") $(tab).replaceChildren();
  select(tab);
  sidebar();
});
// The bar's line: what has played. It glides from one poll to the next and jumps when the song does.
let line = 0;
function played() {
  const bar = $("mini-seek");
  const at = Number(bar.value) / (Number(bar.max) || 1);
  const step = (at - line) * Number(bar.max);
  line = at;
  $("mini").classList.toggle("glide", step > 0 && step < 2.5 && !seeking);
  $("mini").style.setProperty("--played", at);
}
// The time under the pointer, above the line.
$("mini-seek").addEventListener("pointermove", (event) => {
  const tip = $("seek-tip");
  const width = $("mini").clientWidth;
  const at = Math.min(1, Math.max(0, event.offsetX / width));
  tip.textContent = clock(at * Number($("mini-seek").max));
  tip.style.translate = Math.min(width - tip.offsetWidth - 4, Math.max(4, at * width - tip.offsetWidth / 2)) + "px 0";
});
// Silent, low or loud (src/ui/shell.rs: under half is low).
function volumeIcon() {
  const volume = Number($("bar-volume").value);
  $("volume-tip").textContent = Math.round(100 * volume) + "%";
  $("bar-mute").title = volume ? "Mute" : "Unmute";
  $("bar-mute").setAttribute("aria-label", $("bar-mute").title);
  $("bar-volume-icon").setAttribute("href", volume === 0 ? "#i-volume-off" : volume < 0.5 ? "#i-volume-low" : "#i-volume");
}

// The menu takes its new width at once; the page slides the difference (src/ui/shell.rs: .28 s).
// Two lines of the description; a click shows the rest.
$("page-about").addEventListener("click", (event) => {
  const about = event.currentTarget;
  about.setAttribute("aria-expanded", String(about.getAttribute("aria-expanded") !== "true"));
});
$("burger").addEventListener("click", () => {
  const by = document.body.classList.toggle("collapsed") ? 160 : -160;
  if (still()) return;
  for (const part of document.querySelectorAll(".topbar, main > section:not([hidden])")) part.animate([{ transform: "translateX(" + by + "px)" }, {}], { duration: 182, easing: "cubic-bezier(.4, 0, .6, 1)" });
});
$("close").addEventListener("click", () => $("now").close());
$("seek").addEventListener("input", () => {
  seeking = true;
  $("position").textContent = clock(Number($("seek").value));
});
$("mini-seek").addEventListener("input", () => {
  seeking = true;
  played();
});
for (const id of ["seek", "mini-seek"]) {
  $(id).addEventListener("change", async () => {
    await send("seek", { position: Number($(id).value) });
    seeking = false;
  });
}
// The volume follows the slider while it slides: one request at a time, the newest value next.
let volumeNext = null;
async function setVolume(volume) {
  volumeNext = volume;
  if (volumeBusy) return;
  volumeBusy = true;
  while (volumeNext !== null) {
    const next = volumeNext;
    volumeNext = null;
    await send("volume", { volume: next });
  }
  volumeBusy = false;
}
for (const id of ["volume", "bar-volume"]) {
  $(id).addEventListener("input", (event) => setVolume(Number(event.target.value)));
  $(id).addEventListener("input", volumeIcon);
  $(id).addEventListener("change", (event) => event.target.blur());
}
// iOS Safari shows :active (the buttons' press light) only with a touch listener.
document.addEventListener("touchstart", () => {}, { passive: true });

// The speaker silences and gives back the volume there was.
let loud = 0.6;
$("bar-mute").addEventListener("click", () => {
  const { volume } = state;
  if (volume) loud = volume;
  $("bar-volume").value = state.volume = volume ? 0 : loud;
  volumeIcon();
  fillRanges();
  setVolume(state.volume);
});
$("bar-time").addEventListener("click", () => {
  localStorage.setItem("time-left", localStorage.getItem("time-left") === "1" ? "0" : "1");
  barTime();
});
// The right button opens a song's own menu, where the pointer is.
addEventListener("contextmenu", (event) => {
  if (!mouse.matches || event.target.closest("#menu, #v-local")) return;
  const more = event.target.closest("#mini") ? $("bar-more") : event.target.closest(".songs li, .cards li")?.querySelector(":scope > .act:not(.rate, .drop)");
  if (!more) return;
  event.preventDefault();
  more.click();
  point = [event.clientX, event.clientY];
  place();
});

$("now-queue").addEventListener("click", () => {
  $("now").close();
  select("queue");
  remember();
});
// Widen a scrollbar while the pointer is on it or within 20px (app.css .sb-hot).
let hotBar = null;
addEventListener("pointermove", (event) => {
  if (event.pointerType === "touch" || event.buttons) return; // a drag keeps the bar it holds
  let el = event.target;
  for (; el && el !== document.body && el !== document.documentElement; el = el.parentElement) {
    if (el.scrollHeight <= el.clientHeight || !/auto|scroll/.test(getComputedStyle(el).overflowY)) continue;
    const gap = el.getBoundingClientRect().right - event.clientX;
    if (gap >= 0 && gap <= 20) break;
  }
  // None of the boxes: the page's own bar, at the window's edge.
  if (!el || el === document.body || el === document.documentElement) el = event.clientX >= document.documentElement.clientWidth - 20 ? document.documentElement : null;
  if (el === hotBar) return;
  hotBar?.classList.remove("sb-hot");
  el?.classList.add("sb-hot");
  hotBar = el;
});
for (const id of ["new-playlist", "side-new"]) $(id).addEventListener("click", () => newPlaylist());
$("ask-no").addEventListener("click", () => $("ask").close());

// Settings, as ytm-rs: categories beside the one picked. A phone shows the list first.
const phone = matchMedia("(max-width: 720px)");
let picked = "account";
// The suggestions: a page of their own on a phone, a list under the box elsewhere.
const placeSuggestions = () => (phone.matches ? $("v-search").prepend($("sug")) : $("search").append($("sug")));
placeSuggestions();
phone.addEventListener("change", placeSuggestions);
// A click beside the Settings sheet closes it. The player bar under it stays in reach.
document.addEventListener("click", (event) => {
  if (phone.matches || $("v-settings").hidden || event.target.closest("#v-settings, #mini, #osk, dialog")) return;
  event.preventDefault();
  event.stopPropagation();
  $("set-close").click();
}, true);

// The category asked for; without one, the last on a wide screen and the list on a phone.
function category(name) {
  if (name) picked = name;
  $("v-settings").dataset.cat = name || (phone.matches ? "" : picked);
  findSettings();
}

// Shows the picked category, or with words typed, every row that has all of them.
function findSettings() {
  const view = $("v-settings");
  const words = $("set-q").value.toLowerCase().split(/\s+/).filter(Boolean);
  const current = view.dataset.cat;
  view.toggleAttribute("data-search", words.length > 0);
  let found = 0;
  for (const panel of view.querySelectorAll(".set-cat")) {
    let heading = null;
    let under = 0; // rows shown below the heading
    let shown = 0;
    for (const part of panel.children) {
      if (part.tagName === "H2") {
        heading = part;
        part.classList.add("nomatch");
        under = 0;
        continue;
      }
      let rows = 0;
      for (const item of part.children) {
        const text = [panel.dataset.name, heading?.textContent, item.textContent, ...[...item.querySelectorAll("[placeholder], [aria-label]")].map((el) => el.placeholder || el.ariaLabel)].join(" ").toLowerCase();
        const match = words.every((word) => text.includes(word));
        item.classList.toggle("nomatch", !match);
        if (match && !item.hidden) rows++;
      }
      part.classList.toggle("nomatch", !rows);
      under += rows;
      shown += rows;
      if (under) heading?.classList.remove("nomatch");
    }
    panel.hidden = words.length ? !shown : panel.dataset.cat !== current;
    found += shown;
  }
  $("set-none").hidden = !words.length || found > 0;
  const name = view.querySelector('.set-cat[data-cat="' + current + '"]')?.dataset.name;
  $("set-crumb").textContent = words.length ? "Search results" : name || "";
  for (const button of view.querySelectorAll("[data-go-cat]")) button.toggleAttribute("aria-current", !words.length && button.dataset.goCat === current);
}

for (const button of $("v-settings").querySelectorAll("[data-go-cat]")) {
  button.addEventListener("click", () => {
    $("set-q").value = "";
    const name = button.dataset.goCat;
    category(name);
    const here = { ...history.state, cat: name };
    if (phone.matches && !history.state?.deep) history.pushState({ ...here, deep: true }, "");
    else history.replaceState(here, "");
    $("v-settings").querySelector(".set-body").scrollTop = 0;
  });
}
$("set-q").addEventListener("input", findSettings);
$("set-back").addEventListener("click", () => (history.state?.deep ? history.back() : category()));
// Past a phone's category and the list under it, to the view Settings was opened from.
$("set-close").addEventListener("click", () => history.go(history.state?.deep ? -2 : -1));
addEventListener("keydown", (event) => {
  if (event.key !== "/" || event.ctrlKey || event.metaKey || event.altKey || $("v-settings").hidden) return;
  if (event.target.matches?.("input, textarea, select") || document.querySelector("dialog[open]")) return;
  event.preventDefault();
  if (phone.matches && $("v-settings").dataset.cat) $("set-back").click();
  $("set-q").focus();
});
phone.addEventListener("change", () => {
  if (!$("v-settings").hidden) category(history.state?.cat);
});
// Rows that arrive or change while a search is up are searched too.
new MutationObserver(() => {
  if ($("set-q").value) findSettings();
}).observe($("v-settings").querySelector(".set-body"), { childList: true, subtree: true });

// Listen together: drawn from the player's state.
function jam(room) {
  const now = JSON.stringify(room);
  if (now === shownJam) return;
  shownJam = now;
  const inside = Boolean(room.code);
  $("jam-lobby").hidden = inside;
  $("jam-room").hidden = !inside;
  $("jam-status").textContent = room.error || room.notice || (inside && room.connecting ? "Connecting…" : "");
  if (!inside) return;
  $("jam-code-shown").textContent = room.code;
  $("jam-link").textContent = room.link;
  $("jam-share").textContent = room.host ? "Share this code or link with friends" : "You’re in the jam";
  $("jam-members").replaceChildren(...room.members.map((m) => {
    const entry = node("li", "", m.name + (m.you ? " (you)" : ""));
    if (m.host) entry.append(node("small", "", "Host"));
    return entry;
  }));
  $("jam-count").textContent = "Listening: " + room.members.length;
  for (const line of document.querySelectorAll("[data-host]")) line.hidden = !room.host || ("adding" in line.dataset && !room.adding);
  $("jam-follow").hidden = room.host;
  $("jam-follow").querySelector("small").textContent = room.adding ? (room.control ? "You can add songs and control playback." : "Songs you play are added to the queue. The host controls playback.") : room.control ? "You can control playback. The host turned off adding songs." : "The host controls the queue and playback.";
  $("jam-end").textContent = room.host ? "End the jam" : "Leave the jam";
  $("jam-end-hint").textContent = room.host ? "Everyone leaves; your music keeps playing." : "The music keeps playing here, on your own.";
  for (const box of document.querySelectorAll("[data-jam]")) box.checked = room[box.dataset.jam];
  for (const chip of document.querySelectorAll("[data-cap]")) chip.setAttribute("aria-pressed", String(Number(chip.dataset.cap) === (room.cap ?? 0)));
  for (const chip of document.querySelectorAll("[data-order]")) chip.setAttribute("aria-pressed", String((chip.dataset.order === "listener") === room.by_listener));
  $("jam-leave").textContent = room.host ? "End jam" : "Leave";
}

$("jam-start").addEventListener("click", () => send("jam/start", { name: $("jam-name").value }));
$("jam-join").addEventListener("submit", (event) => {
  event.preventDefault();
  send("jam/join", { code: $("jam-code").value, name: $("jam-name").value });
});
$("jam-leave").addEventListener("click", () => send("jam/leave", {}));
for (const box of document.querySelectorAll("[data-jam]")) {
  box.addEventListener("change", () => send("jam/control", { [box.dataset.jam]: box.checked }));
}
for (const chip of document.querySelectorAll("[data-cap]")) {
  chip.addEventListener("click", () => send("jam/control", { cap: Number(chip.dataset.cap) }));
}
for (const chip of document.querySelectorAll("[data-order]")) {
  chip.addEventListener("click", () => send("jam/control", { by_listener: chip.dataset.order === "listener" }));
}
// Not navigator.clipboard: it isn't there over plain http.
function copy(words, done = "Copied") {
  const from = document.activeElement;
  const box = node("textarea", "");
  box.value = words;
  // Inside an open modal: the page behind it can't be selected.
  (document.querySelector("dialog:modal") || document.body).append(box);
  box.select();
  if (document.execCommand("copy")) say(done);
  else say(words, 0); // left up to copy by hand
  box.remove();
  from?.focus();
}
$("jam-copy-link").addEventListener("click", () => copy($("jam-link").textContent));
$("jam-copy-code").addEventListener("click", () => copy($("jam-code-shown").textContent));

// Transfer from Spotify, asked again while its page shows.
async function transfer() {
  clearTimeout(transfer.timer);
  if ($("v-transfer").hidden) return;
  try {
    drawTransfer(await api("spotify"));
  } catch (error) {
    say(error.message, 8000);
  }
  if (!$("v-transfer").hidden) transfer.timer = setTimeout(transfer, 1500);
}

async function spotify(path, body = {}) {
  try {
    say("");
    drawTransfer(await api("spotify/" + path, body));
  } catch (error) {
    say(error.message, 8000);
  }
}

// The Spotify rows in Settings > Connections; asked again while the library loads.
async function spotifyAccount(path, body) {
  clearTimeout(spotifyAccount.timer);
  try {
    const { account } = await api(path ? "spotify/" + path : "spotify", body);
    const signedIn = account.state === "in";
    $("sp-state").textContent = signedIn ? "Signed in to Spotify" + (account.name ? " as " + account.name : "") + "."
      : account.state === "loading" ? "Loading your Spotify library…"
      : account.state === "failed" ? account.error
      : "Not signed in. Needed for Liked Songs and private playlists. Public playlists work without it.";
    $("v-settings").querySelector('[data-site="spotify"]').hidden = signedIn;
    $("sp-cookie").hidden = signedIn;
    $("sp-signout").hidden = !signedIn;
    if (account.state === "loading" && !$("v-settings").hidden) spotifyAccount.timer = setTimeout(spotifyAccount, 1500);
  } catch (error) {
    say(error.message, 8000);
  }
}

$("sp-open").addEventListener("click", () => { select("transfer"); remember(); });
$("sp-signout").addEventListener("click", () => spotifyAccount("signout", {}));
$("sp-paste").addEventListener("click", () => {
  $("sp-form").hidden = !$("sp-form").hidden;
  $("sp-paste").setAttribute("aria-expanded", String(!$("sp-form").hidden));
  if (!$("sp-form").hidden) $("sp-dc").focus();
});
$("sp-form").addEventListener("submit", (event) => {
  event.preventDefault();
  spotifyAccount("cookie", { sp_dc: $("sp-dc").value });
  $("sp-dc").value = "";
});

function drawTransfer(data) {
  const now = JSON.stringify(data);
  if (now === shownTransfer) return;
  shownTransfer = now;
  const { account, job, resumable } = data;
  const parts = [];
  const text = (words, className = "hint") => node("p", className, words);
  const button = (label, run, className = "pill quiet") => {
    const el = node("button", className, label);
    el.type = "button";
    el.addEventListener("click", run);
    return el;
  };
  const panel = (title, ...content) => {
    const box = node("div", "panel");
    box.append(...content.filter(Boolean));
    parts.push(...(title ? [node("h2", "", title)] : []), box);
  };
  if (job) {
    const [read, total] = job.read;
    const doubt = job.doubt;
    const done = job.phase === "done" || job.phase === "failed";
    panel(job.name || "Spotify",
      text({
        reading: "Reading from Spotify: " + read + " of " + total,
        searching: "Finding songs: " + job.searched + " of " + total,
        checking: "Looking again at the doubtful ones…",
        review: "Songs left to check: " + job.left,
        saving: "Adding: " + job.saving[0] + " of " + job.saving[1],
        done: job.summary && "Done. " + job.summary.added + " songs added.",
        failed: job.error,
      }[job.phase] || ""),
      done ? button("Close", () => spotify("dismiss"), "pill") : button("Cancel transfer", () => spotify("cancel")));
    if (doubt) {
      panel("Is this the same song?",
        text(doubt.title + " by " + doubt.artists + (doubt.duration ? " (" + clock(doubt.duration) + ")" : ""), "name"),
        ...doubt.candidates.map((c, pick) => button(c.title + " — " + c.artists + (c.duration ? " (" + clock(c.duration) + ")" : "") + (c.video ? " [video]" : ""), () => spotify("decide", { at: doubt.at, pick }), "choice")),
        doubt.current && button("Keep the match found", () => spotify("decide", { at: doubt.at }), "pill"),
        button("Skip this song", () => spotify("decide", { at: doubt.at, skip: true })),
        button("Keep the rest as they are", () => spotify("finish")));
    }
  } else if (resumable) {
    panel("Unfinished transfer",
      text(resumable.name + " (" + resumable.searched + " of " + resumable.total + ")"),
      button("Continue", () => spotify("start", { source: resumable.key, liked: resumable.liked, resume: true }), "pill"));
  }
  if (account.state === "loading") panel("", text("Loading your Spotify library…"));
  if (account.state === "failed") panel("", text(account.error, "bad"));
  if (account.state === "in") {
    if (!job) {
      panel("Your playlists", ...account.library.map((list) => button(list.name + (list.count ? " (" + list.count + ")" : ""), () => spotify("start", { source: list.key, liked: list.key === "liked" }), "choice")));
    }
  } else if (account.state !== "loading") {
    const open = node("button", "pill gsignin-open", "Sign in to Spotify");
    open.type = "button";
    open.dataset.site = "spotify";
    const manual = node("details", "");
    const field = node("label", "field", "sp_dc cookie from open.spotify.com");
    const input = node("input", "");
    input.type = "password";
    input.autocomplete = "off";
    field.append(input);
    manual.append(node("summary", "hint", "Or paste the cookie by hand"), field, button("Sign in to Spotify", () => spotify("cookie", { sp_dc: input.value }), "pill"));
    panel("Sign in with Spotify", text("Spotify’s own page, run on the Pi."), open, manual);
  }
  if (!job) {
    const field = node("label", "field", "Playlist link");
    const link = node("input", "");
    link.type = "url";
    link.placeholder = "https://open.spotify.com/playlist/…";
    field.append(link);
    panel("From a link", text("Public playlists work without signing in to Spotify."), field, button("Transfer", () => link.value.trim() && spotify("start", { source: link.value }), "pill"));
  }
  if (account.state === "in") panel("", text("Signed in to Spotify" + (account.name ? " as " + account.name : "")), button("Sign out of Spotify", () => spotify("signout")));
  $("transfer").replaceChildren(...parts);
}

// Behind the pages and Now playing: the cover, tinted toward its own accent, blurred and dimmed,
// as src/art.rs makes it. All of it is this browser's work, not the Pi's.
const smooth = (from, to, v) => {
  const t = Math.min(1, Math.max(0, (v - from) / (to - from)));
  return t * t * (3 - 2 * t);
};
const luma = (c) => 0.299 * c[0] + 0.587 * c[1] + 0.114 * c[2];
const lift = (c, cap) => {
  const k = Math.min(cap, Math.max(1, 220 / Math.max(...c, 1)));
  return c.map((v) => Math.min(255, v * k));
};

// The accent (0..255) and how colorful the cover is (0..1): the strongest hue of its bright, vivid
// pixels; without one its mean, faded to gray as the color drains.
function analyse(px) {
  const n = px.length;
  const sum = [0, 0, 0];
  const bins = Array.from({ length: 12 }, () => [0, 0, 0, 0, 0]);
  let chroma = 0;
  let vivid = 0;
  for (const p of px) {
    const [r, g, b] = p.map((v) => v / 255);
    const max = Math.max(r, g, b);
    const d = max - Math.min(r, g, b);
    sum[0] += r;
    sum[1] += g;
    sum[2] += b;
    chroma += d;
    if (max <= 0.45) continue;
    const score = (d / max) ** 2 * (1 - Math.abs(max - 0.75)) * smooth(0.45, 0.6, max);
    if (score <= 0.05) continue;
    const hue = max === r ? ((g - b) / d + 6) % 6 : max === g ? (b - r) / d + 2 : (r - g) / d + 4;
    const bin = bins[Math.min(11, Math.floor(hue * 2))];
    [r * score, g * score, b * score, score, 1].forEach((v, i) => (bin[i] += v));
    vivid++;
  }
  const mean = sum.map((v) => (v / n) * 255);
  const color = smooth(0.05, 0.26, Math.min(1, chroma / n + (vivid / n) * 0.35));
  const groups = bins.map((bin, i) => bin.map((v, c) => v + bins[(i + 11) % 12][c] + bins[(i + 1) % 12][c]));
  const best = groups.filter((g, i) => bins[i][3] * 4 >= g[3] && g[4] / n >= 0.015).sort((a, b) => b[3] - a[3])[0];
  const neutral = luma(mean) > 153 ? 140 : 210;
  if (best) return [lift([0, 1, 2].map((c) => (best[c] / best[3]) * 255), 3.5), color];
  const keep = Math.min(1, color * 2);
  return [lift(mean, 3).map((v) => neutral + (v - neutral) * keep), color];
}

function boxBlur(px, n, r) {
  for (const [step, line] of [[1, n], [n, 1]]) {
    const out = new Array(px.length);
    for (let l = 0; l < n; l++) {
      const at = (i) => px[l * line + Math.min(n - 1, Math.max(0, i)) * step];
      const sum = [0, 0, 0];
      for (let i = -r; i <= r; i++) for (let c = 0; c < 3; c++) sum[c] += at(i)[c];
      for (let i = 0; i < n; i++) {
        out[l * line + i * step] = sum.map((v) => v / (2 * r + 1));
        for (let c = 0; c < 3; c++) sum[c] += at(i + r + 1)[c] - at(i - r)[c];
      }
    }
    px = out;
  }
  return px;
}

// A color's relative luminance, 0 to 1, and how two of them read on each other (WCAG).
const glow = (c) => c.reduce((s, v, i) => s + [0.2126, 0.7152, 0.0722][i] * (v / 255 <= 0.04045 ? v / 255 / 12.92 : ((v / 255 + 0.055) / 1.055) ** 2.4), 0);
const contrast = (a, b) => (Math.max(glow(a), glow(b)) + 0.05) / (Math.min(glow(a), glow(b)) + 0.05);
const mixed = (a, b, t) => a.map((v, i) => v + (b[i] - v) * t);

// The playing title's color: the accent, with only as much white as it takes to reach 4.5:1 on
// its row (src/theme.rs, lighten). `behind`: what the page shows there; the row's own fill,
// at most .12 under the pointer, comes on top.
function lighten(accent, behind) {
  const white = [255, 255, 255];
  const row = mixed(behind, white, 0.12);
  let t = 0;
  while (t < 1 && contrast(mixed(accent, white, t).map(Math.round), row) < 4.5) t += 1 / 256;
  return `rgb(${mixed(accent, white, Math.min(1, t)).map(Math.round).join(" ")})`;
}

// The backdrop drifts, turns and grows a little, 48 s one way and 48 s back, while a song plays.
// Five steps a second, about 2px each, drawn inside the small canvas: turning the canvas itself
// took a browser without a graphics chip some 100 ms a step (measured), this next to nothing.
let drifted = 0;
function paintDrift(canvas) {
  if (!canvas?.cover) return;
  const way = 1 - Math.abs(1 - (drifted / 48) % 2);
  const t = way * way * (3 - 2 * way);
  const pen = canvas.getContext("2d");
  const { width: n } = canvas;
  pen.setTransform(1, 0, 0, 1, n * (0.47 + 0.06 * t), n * (0.52 - 0.04 * t));
  pen.rotate((t * 8 * Math.PI) / 180);
  pen.scale(1.08 + 0.12 * t, 1.08 + 0.12 * t);
  pen.drawImage(canvas.cover, -n / 2, -n / 2, n, n);
}
// Only the backdrop in sight: Now playing covers the page's.
const paintBackdrop = () => paintDrift(document.querySelector($("now").open ? "#now > .backdrop canvas:last-child" : "body > .backdrop canvas:last-child"));
setInterval(() => {
  if (document.hidden || !document.body.classList.contains("playing") || still()) return;
  drifted += 0.2;
  paintBackdrop();
}, 200);
$("now").addEventListener("close", paintBackdrop);

$("mini-cover").addEventListener("load", () => {
  const n = 64;
  if ($("mini-cover").getAttribute("src") === BLANK) {
    // No picture, no colors of one: the app's own, on plain black.
    for (const name of ["--accent", "--on-accent", "--knob", "--tint", "--lit"]) document.documentElement.style.removeProperty(name);
    $("now").style.removeProperty("--lit");
    for (const old of document.querySelectorAll(".backdrop canvas")) old.remove();
    return;
  }
  const small = document.createElement("canvas");
  small.width = small.height = n;
  const pen = small.getContext("2d", { willReadFrequently: true });
  pen.drawImage($("mini-cover"), 0, 0, n, n);
  const image = pen.getImageData(0, 0, n, n);
  let px = Array.from({ length: n * n }, (_, i) => [...image.data.subarray(i * 4, i * 4 + 3)]);
  const [accent, color] = analyse(px);

  // On the dark page an accent needs some light to read; what lies on it is black or white by its own.
  const wash = Math.min(1, Math.max(0, (90 - luma(accent)) / (255 - luma(accent))));
  const shown = accent.map((v) => Math.round(v + (255 - v) * wash));
  const { style } = document.documentElement;
  style.setProperty("--accent", `rgb(${shown.join(" ")})`);
  style.setProperty("--on-accent", luma(shown) > 125 ? "#0f0f0f" : "#fff");
  style.setProperty("--knob", shown[0] + shown[1] + shown[2] > 620 ? "#181818" : "#fff");
  const tint = px.reduce((s, p) => s.map((v, c) => v + p[c] / px.length), [0, 0, 0]);
  style.setProperty("--tint", `rgb(${tint.map(Math.round).join(" ")})`);
  if (document.documentElement.classList.contains("kiosk")) { // the Pi's own screen keeps a plain tint, .45 at its top
    style.setProperty("--lit", lighten(shown, tint.map((v) => v * 0.45)));
    return;
  }

  const bright = px.reduce((s, p) => s + luma(p), 0) / px.length / 255;
  const level = px.reduce((s, p) => s + Math.max(...p), 0) / px.length;
  const k = Math.min(1, 110 / Math.max(1, luma(accent)), level / Math.max(1, ...accent));
  px = px.map((p) => {
    const pull = (1 - smooth(0, 0.5, luma(p) / 255)) * 0.45 * color;
    return p.map((v, c) => ((v + (accent[c] * k - v) * pull) / 255) ** 2.2);
  });
  for (let pass = 0; pass < 3; pass++) px = boxBlur(px, n, 6);
  const light = px.map((p, i) => {
    const c = p.map((v) => 255 * v ** (1 / 2.2));
    const gray = luma(c);
    for (let j = 0; j < 3; j++) image.data[i * 4 + j] = gray + (c[j] - gray) * 1.5;
    return glow([...image.data.subarray(i * 4, i * 4 + 3)]);
  }).sort((a, b) => a - b)[Math.floor((px.length - 1) * 0.9)];
  // Its lighter parts, as the gray that reads the same: what a title has to stand out from.
  const gray = 255 * (light <= 0.0031308 ? 12.92 * light : 1.055 * light ** (1 / 2.4) - 0.055);
  pen.putImageData(image, 0, 0);
  // Smoothed out to its full size once, so the drift's steps cost next to nothing.
  const whole = document.createElement("canvas");
  whole.width = whole.height = 256;
  const wide = whole.getContext("2d");
  wide.imageSmoothingQuality = "high";
  wide.drawImage(small, 0, 0, 256, 256);
  for (const box of document.querySelectorAll(".backdrop")) {
    const canvas = document.createElement("canvas");
    canvas.width = canvas.height = 256;
    canvas.cover = whole;
    paintDrift(canvas);
    // Pages show it at half, Now playing at .85; a bright cover is dimmed further, for the white text.
    const dim = box.closest("#now") ? 0.85 : 0.5;
    const shine = bright * dim * 0.7;
    const level = dim * (shine > 0.2 ? (0.2 + 0.1 * (1 - Math.exp((0.2 - shine) / 0.1))) / shine : 1);
    canvas.style.setProperty("--dim", level);
    // Where the lists start, under little of the shade: .12 on a page, .18 in Now playing.
    const now = box.closest("#now");
    (now || document.documentElement).style.setProperty("--lit", lighten(shown, Array(3).fill(gray * level * (now ? 0.82 : 0.88))));
    for (const old of box.children) old.classList.add("leaving");
    box.append(canvas);
    setTimeout(() => {
      while (box.firstChild && box.firstChild !== canvas && canvas.isConnected) box.firstChild.remove();
    }, 1500);
  }
});

// Kept in this browser only: it is how this screen looks.
$("spin").checked = localStorage.getItem("spin") === "1";
document.body.classList.toggle("record", $("spin").checked);
$("spin").addEventListener("change", () => {
  localStorage.setItem("spin", $("spin").checked ? "1" : "");
  document.body.classList.toggle("record", $("spin").checked);
});
$("fullscreen").addEventListener("click", () => {
  if (document.fullscreenElement) document.exitFullscreen();
  else document.documentElement.requestFullscreen?.();
});

// Loaded again (a refresh, or the player was restarted): back to the page that was open.
const left = history.state?.pages?.length || !["home", "search", undefined].includes(history.state?.tab) ? history.state : null;
if (!left) history.replaceState({ tab: "home", pages: [] }, "");
loadSettings();
feed("home");
poll().then(() => left && tab === "home" && !pages.length && dispatchEvent(new PopStateEvent("popstate", { state: left })));

// Spotify's own sign-in page, run on the Pi (web_browser.rs) and shown here. Google's refuses
// such a browser, so YouTube Music signs in through the extension.
let gTurn = 0;
const gSend = (body) => api("browser", body).catch((error) => say(error.message, 8000));

async function gWatch() {
  const turn = ++gTurn;
  let seq = -1;
  while (turn === gTurn && $("gsignin").open) {
    let status;
    try {
      status = await api("browser");
    } catch (error) {
      $("g-status").textContent = error.message;
      return;
    }
    if (turn !== gTurn) return;
    if (status.done) {
      $("gsignin").close();
      say("Signed in.");
      return location.reload();
    }
    if (!status.running) {
      $("g-status").textContent = status.error || "The sign-in closed. Open it again.";
      return;
    }
    if (status.seq !== seq && status.seq) {
      seq = status.seq;
      $("g-frame").src = "/api/browser/frame?n=" + seq;
      $("g-status").textContent = "Click a field in the picture, then type below.";
    }
    await new Promise((done) => setTimeout(done, 800));
  }
}

// Delegated: the Transfer page builds its button later.
document.addEventListener("click", async (event) => {
    const button = event.target.closest(".gsignin-open");
    if (!button) return;
    $("g-frame").removeAttribute("src");
    $("g-status").textContent = "Starting the browser on the Pi. This takes about 15 seconds.";
    $("gsignin").showModal();
    await gSend({ action: "start" });
    gWatch();
});
$("g-frame").addEventListener("click", (event) => {
  const box = $("g-frame").getBoundingClientRect();
  gSend({ action: "click", x: (event.clientX - box.left) * 400 / box.width, y: (event.clientY - box.top) * 700 / box.height });
});
$("g-form").addEventListener("submit", async (event) => {
  event.preventDefault();
  const text = $("g-text").value;
  $("g-text").value = "";
  if (text) await gSend({ action: "text", text });
  await gSend({ action: "key", key: "Enter" });
});
$("g-type").addEventListener("click", () => {
  const text = $("g-text").value;
  $("g-text").value = "";
  if (text) gSend({ action: "text", text });
});
$("g-back").addEventListener("click", () => gSend({ action: "key", key: "Backspace" }));
$("g-show").addEventListener("change", () => { $("g-text").type = $("g-show").checked ? "text" : "password"; });
$("g-close").addEventListener("click", () => $("gsignin").close());
$("gsignin").addEventListener("close", () => {
  gTurn++;
  $("g-text").value = "";
  gSend({ action: "stop" });
});

// Aeri Link: pairing Aeri on a phone with this player.
let linkTimer;
async function aeriLink(body) {
  clearTimeout(linkTimer);
  try {
    const data = await api("link", body);
    $("link-on").checked = data.on;
    $("link-more").hidden = !data.on;
    const where = data.address?.length ? " This player: " + data.address.join(" or ") + "." : "";
    $("link-state").textContent = data.code
      ? "Type " + data.code + " in Aeri on your phone within " + data.left + " s." + where
      : data.phones.length ? "" : "No phone is paired yet.";
    $("link-pair").textContent = data.code ? "Cancel" : "Pair phone";
    $("link-pair").onclick = () => aeriLink({ pair: !data.code });
    $("link-phones").replaceChildren(...data.phones.map((p) => {
      const li = node("li", "set-line");
      const label = node("span", "");
      label.append(node("b", "", p.name), node("small", "", p.here ? "Connected" : "Not connected"));
      const forget = node("button", "pill quiet", "Forget");
      forget.type = "button";
      forget.addEventListener("click", () => aeriLink({ forget: p.id }));
      li.append(label, forget);
      return li;
    }));
    // The code counts down, and a phone that pairs shows up.
    if (data.code) linkTimer = setTimeout(aeriLink, 1000);
  } catch (error) {
    say(error.message, 8000);
  }
}
$("link-on").addEventListener("change", () => aeriLink({ on: $("link-on").checked }));
aeriLink();

// One-press presets, with the desktop's numbers (src/ui/song_sound.rs, Vibe).
const VIBES = {
  slowed: { speed: 0.85, keep_pitch: false, pitch: 0, reverb: 55, room: 1, bass: 30 },
  daycore: { speed: 0.75, keep_pitch: false, pitch: 0, reverb: 65, room: 2, bass: 20 },
  nightcore: { speed: 1.25, keep_pitch: false, pitch: 0, reverb: 0, bass: 10 },
  spedup: { speed: 1.15, keep_pitch: true, pitch: 0, reverb: 10, room: 0, bass: 15 },
  normal: { speed: 1, keep_pitch: true, pitch: 0, reverb: 0, bass: 0 },
};
for (const button of document.querySelectorAll("[data-vibe]")) {
  button.addEventListener("click", async () => {
    try {
      applySettings(await api("settings", VIBES[button.dataset.vibe]));
    } catch (error) {
      say(error.message, 8000);
    }
  });
}

function menuChoice(label, run) {
  const button = node("button", "choice", label);
  button.type = "button";
  button.addEventListener("click", () => {
    $("menu").close();
    run();
  });
  return button;
}

async function notInterested(item, entry) {
  if (await send("not_interested", { id: item.id, kind: item.kind })) entry.remove();
}

// Recently played goes further back as its end comes near.
function olderListens(data, list, alive) {
  if (!data.continuation) return;
  let token = data.continuation;
  const used = new Set();
  const end = node("li", "hint", "Loading older songs…");
  list.append(end);
  const watch = new IntersectionObserver(async ([entry]) => {
    if (!entry.isIntersecting || used.has(token)) return;
    used.add(token);
    try {
      const next = await api("history?more=" + encodeURIComponent(token));
      if (!alive()) return watch.disconnect();
      const before = data.tracks.length;
      data.tracks.push(...next.tracks);
      end.before(...songRows(next.tracks, (song, i) => data.extra?.(song, before + i) || []));
      token = next.continuation;
      watch.unobserve(end);
      if (token && !used.has(token)) watch.observe(end);
      else end.remove();
    } catch (error) {
      used.delete(token);
      say(error.message, 8000);
    }
  }, { rootMargin: "400px" });
  watch.observe(end);
}

// Listen again's own page: its songs in a random order.
function shuffleAgain(mine) {
  const songs = mine.items.filter((item) => item.kind === "song");
  if (songs.length < 2 || $("page-actions").querySelector("[data-shuffle]")) return;
  const button = action("Shuffle", () => {
    const ids = mine.items.filter((item) => item.kind === "song").map((item) => item.id);
    for (let i = ids.length - 1; i > 0; i--) {
      const j = Math.floor(Math.random() * (i + 1));
      [ids[i], ids[j]] = [ids[j], ids[i]];
    }
    send("play_list", { ids, index: 0 });
  });
  button.dataset.shuffle = "";
  $("page-actions").append(button);
}

// Song info: the day a video was uploaded, when YouTube says.
async function uploadedOn(id, box) {
  try {
    const { day } = await api("uploaded?id=" + encodeURIComponent(id));
    if (day == null || state?.track?.id !== id || !box.isConnected) return;
    const date = new Date(day * 86400000).toLocaleDateString("en-US", { year: "numeric", month: "long", day: "numeric", timeZone: "UTC" });
    box.append(node("p", "label", "Uploaded"), node("p", "", date));
  } catch {}
}

// Song info: how often it was played, as YouTube Music counts.
async function playsOf(id, box) {
  try {
    const { plays } = await api("plays?id=" + encodeURIComponent(id));
    if (!plays || state?.track?.id !== id || !box.isConnected) return;
    box.append(node("p", "label", "Plays"), node("p", "", String(plays)));
  } catch {}
}

// The radio's mixes over Up next.
let chipsShown = "";
function drawChips() {
  const chips = state?.chips || [];
  const key = JSON.stringify(chips);
  if (key === chipsShown) return;
  chipsShown = key;
  $("radio-chips").hidden = !chips.length;
  $("radio-chips").replaceChildren(...chips.map((c) => {
    const button = node("button", "chip", c.title);
    button.type = "button";
    button.setAttribute("aria-pressed", String(c.selected));
    button.addEventListener("click", () => send("radio/chip", { mix: c.mix }));
    return button;
  }));
}

// The heart says how many like the song playing.
let likesFor = "";
async function drawLikes() {
  const id = state?.track?.id || "";
  if (id === likesFor || document.hidden) return;
  likesFor = id;
  const count = $("like-count");
  count.textContent = "Like";
  if (!id) return;
  try {
    const { likes } = await api("likes?id=" + encodeURIComponent(id));
    if (likesFor === id && likes != null) count.textContent = Intl.NumberFormat("en-US", { notation: "compact", maximumFractionDigits: 1 }).format(likes);
  } catch {}
}

// The song's shape over the seek bar, when this device asks for it.
const wave = { on: localStorage.getItem("waveform") === "1", id: "", bars: [], asking: false, after: 0 };
$("wave-on").checked = wave.on;
$("wave-on").addEventListener("change", () => {
  wave.on = $("wave-on").checked;
  localStorage.setItem("waveform", wave.on ? "1" : "0");
  wave.id = "";
  drawWave();
});
async function drawWave() {
  const id = state?.track?.id || "";
  if (id !== wave.id) Object.assign(wave, { id, bars: [], after: Date.now() + 4000 });
  const canvas = $("wave");
  // Not before the song has had time to arrive; asked again until it has.
  if (wave.on && id && !wave.bars.length && !wave.asking && !document.hidden && Date.now() > wave.after) {
    wave.asking = true;
    try {
      const { bars } = await api("wave");
      if (wave.id === id) Object.assign(wave, { bars, after: Date.now() + 10000 });
    } catch {
      wave.after = Date.now() + 10000;
    }
    wave.asking = false;
  }
  canvas.hidden = !wave.on || !wave.bars.length;
  if (canvas.hidden || !canvas.clientWidth) return;
  [canvas.width, canvas.height] = [canvas.clientWidth, canvas.clientHeight];
  const paint = canvas.getContext("2d");
  const step = canvas.width / wave.bars.length;
  const played = state.duration > 0 ? state.position / state.duration : 0;
  const color = getComputedStyle(canvas).color;
  wave.bars.forEach((bar, i) => {
    const height = Math.max(2, bar * canvas.height);
    paint.globalAlpha = i / wave.bars.length < played ? 1 : 0.3;
    paint.fillStyle = color;
    paint.fillRect(i * step, (canvas.height - height) / 2, Math.max(1, step - 1), height);
  });
}

// DNS over HTTPS. A custom address is never sent back, so its field starts empty.
async function dnsSetting(body) {
  try {
    const { mode, restart } = await api("dns", body);
    $("dns-mode").value = mode;
    $("dns-form").hidden = mode !== "custom";
    if (restart) $("dns-note").textContent = "Saved. It starts with the player's next start.";
  } catch (error) {
    say(error.message, 8000);
  }
}
$("dns-mode").addEventListener("change", () => {
  if ($("dns-mode").value === "custom") $("dns-form").hidden = false;
  else dnsSetting({ mode: $("dns-mode").value });
});
$("dns-form").addEventListener("submit", (event) => {
  event.preventDefault();
  dnsSetting({ mode: "custom", url: $("dns-url").value });
});
dnsSetting();

setInterval(() => {
  if (!state) return;
  drawChips();
  drawLikes();
  drawWave();
}, 1000);
