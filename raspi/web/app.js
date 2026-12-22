"use strict";

const $ = (id) => document.getElementById(id);
const PLAY = "M8 5v14l11-7z";
const PAUSE = "M6 5h4v14H6zm8 0h4v14h-4z";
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

async function api(path, body) {
  const options = body === undefined ? {} : {
    method: "POST",
    headers: { "X-Requested-With": "aeri", "Content-Type": "application/json" },
    body: JSON.stringify(body),
  };
  const response = await fetch("/api/" + path, options);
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
    if (line.textContent !== text) line.textContent = text;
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
    button.querySelector("path").setAttribute("d", playing ? PAUSE : PLAY);
    button.setAttribute("aria-label", playing ? "Pause" : "Play");
  }
}

async function togglePlay() {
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

const cover = (id) => "/api/cover/" + encodeURIComponent(id);
const compact = new Intl.NumberFormat("en-US", { notation: "compact", maximumFractionDigits: 1 });
const plays = (n) => (n ? compact.format(n) + " plays" : "");

function row(song, onTap, menu) {
  const item = node("li", "");
  const play = node("button", "song");
  play.type = "button";
  const image = node("img", song.round ? "round-art" : "");
  image.src = cover(song.id);
  image.alt = "";
  image.loading = "lazy";
  const words = node("span", "words");
  const by = song.by ? song.artists + " (added by " + song.by + ")" : song.artists;
  const name = node("span", "name", song.title);
  if (song.explicit) name.append(node("abbr", "explicit", "E"));
  words.append(name, node("span", "by", by));
  play.append(image, words, node("span", "album", song.album || ""), node("span", "plays", plays(song.plays)), node("span", "length", song.duration ? clock(song.duration) : ""));
  play.addEventListener("click", onTap);
  item.append(play);
  if (menu) {
    for (const [vote, label] of [["like", "Like"], ["dislike", "Dislike"]]) {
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
    item.append(button);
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
  state = next;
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
    sidebar();
    accountPhoto();
    if (!$("v-library").hidden) library();
    if (!first) {
      // Home and Explore differ by account.
      $("home").replaceChildren();
      $("explore").replaceChildren();
      if (!$("v-home").hidden) feed("home");
      if (!$("v-explore").hidden) feed("explore");
    }
  }
  const track = state.track;
  $("mini").hidden = !track;
  if (!track && $("now").open) $("now").close();
  document.title = track && state.playing ? track.title + " - " + track.artists : "Music RasPi";
  if (track && changed) {
    $("cover").src = $("mini-cover").src = cover(track.id);
  }
  document.documentElement.classList.toggle("tinted", Boolean(track));
  $("title").textContent = $("mini-title").textContent = track ? track.title : "";
  $("artists").disabled = !track?.artist_id;
  rated();
  if (!$("lyrics").hidden) follow();
  $("artists").textContent = state.loading ? "Loading…" : track ? track.artists : "";
  $("mini-artists").textContent = state.loading ? "Loading…" : track ? [track.artists, track.album].filter(Boolean).join(" • ") : "";
  const shown = !state.loading && track && state.quality?.text ? state.quality : null;
  for (const quality of [$("mini-quality"), $("now-quality")]) {
    quality.hidden = !shown;
    if (shown) {
      quality.textContent = shown.text;
      quality.title = shown.source ? "From " + shown.source : "From YouTube Music";
      quality.classList.toggle("lossless", shown.lossless);
      const other = versions().length > 1;
      quality.classList.toggle("pick", other);
      if (other) quality.title += ". Click to change the version.";
    }
  }
  $("bar-time").textContent = clock(seeking ? Number($("mini-seek").value) : state.position) + " / " + clock(state.duration);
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
  // Once, or each poll would keep it up for good.
  if (state.error && state.error !== shownError) say(state.error, 8000);
  shownError = state.error;
  if (state.downloading) say(state.downloading, 0);
  else if (downloading) say("Downloads finished");
  downloading = state.downloading;
  jam(state.jam);

  const key = state.index + " " + state.queue.map((s) => s.id + (s.by || "")).join();
  if (key !== shownQueue) {
    $("queue").classList.toggle("settled", $("queue").childElementCount > 0);
    shownQueue = key;
    $("queue-empty").hidden = state.queue.length > 0;
    $("queue").replaceChildren(...state.queue.map((song, i) => {
      const current = i === state.index;
      const item = row(song, () => send("play", { index: i }), () => songMenu(song, current ? [] : [["Remove from queue", () => send("remove", { index: i })]], true, true));
      item.dataset.queued = "";
      item.classList.toggle("current", current);
      return item;
    }));
    loadRatings();
  }
}

async function send(path, body) {
  try {
    say("");
    const data = await api(path, body);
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
    media.metadata = new MediaMetadata({ title: state.track.title, artist: state.track.artists, album: state.track.album || "", artwork: [{ src: "/api/cover/" + encodeURIComponent(state.track.id), sizes: "226x226" }] });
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
async function poll() {
  // A phone with the screen off keeps looking while it shows the controls.
  if (!document.hidden || (quiet && !quiet.paused)) {
    try {
      const next = await api("state");
      // Back after the Pi was away (a restart or an update): load the page again, it may be new.
      if (lost >= 3) return location.reload();
      lost = 0;
      show(next);
    } catch (error) {
      lost++;
      say(lost < 3 ? error.message : "Reconnecting to the player…", lost < 3 ? 8000 : 0);
    }
  }
  // Quick while a song is on its way, so the bar and the title do not trail behind it.
  setTimeout(poll, lost ? 2000 : state?.loading ? 250 : 1000);
}

// The player only queues from the list it answered last; a row from an older list starts radio.
async function play(id) {
  if (!(await send("play", { id }))) send("radio", { id });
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
  if (await send("delete_download", { id: song.id })) page();
}

async function account() {
  try {
    const { channels, listenbrainz, lastfm, lastfm_available } = await api("account");
    outputs();
    $("fm-state").textContent = lastfm ? "Scrobbling what you play to " + lastfm + "’s profile." : "Scrobble what you play to your Last.fm profile.";
    // A build without an API key cannot use Last.fm: no row for it.
    $("fm").hidden = !lastfm && !lastfm_available;
    $("fm-connect").hidden = Boolean(lastfm);
    $("fm-disconnect").hidden = !lastfm;
    if (lastfm) $("fm-link").hidden = true;
    $("channels").replaceChildren(...channels.map((channel) => {
      const button = node("button", "choice", (channel.current ? "✓ " : "") + channel.name);
      button.type = "button";
      button.addEventListener("click", async () => {
        say("Switching…");
        if (await send("channel", { page_id: channel.page_id })) {
          $("home").replaceChildren();
          $("explore").replaceChildren();
          account();
          accountPhoto();
        }
      });
      return button;
    }));
    $("account-name").textContent = channels.find((channel) => channel.current)?.name || "YouTube Music";
    $("account-state").textContent = channels.length ? "Signed in with Google. Your home feed, library and likes come from this account." : "Not signed in. Sign in from Library.";
    $("channel-row").hidden = !channels.length;
    $("signout").hidden = !channels.length;
    $("lb-state").textContent = listenbrainz ? "Sending what you play to " + listenbrainz + "’s profile." : "Send what you play to your ListenBrainz profile.";
    $("lb-connect").hidden = Boolean(listenbrainz);
    $("lb-form").hidden = Boolean(listenbrainz);
    $("lb-disconnect").hidden = !listenbrainz;
  } catch (error) {
    say(error.message, 8000);
  }
}

// `inRow`: the row it opened from has its own like and dislike on wide screens.
function songMenu(song, extra = [], queued = false, inRow = false) {
  const rating = ratings.get(song.id);
  const wide = matchMedia("(min-width: 721px)").matches;
  const votes = inRow && wide ? [] : [
    ["Like", () => rate(song.id, rating === "like" ? "none" : "like")],
    ["Dislike", () => rate(song.id, rating === "dislike" ? "none" : "dislike")],
  ];
  const choices = [
    ...votes,
    ["Start mix", () => send("radio", { id: song.id })],
    ["Play next", async () => {
      if (await send("queue", { id: song.id, next: true })) say("Playing next");
    }],
    ...(queued ? [] : [["Add to queue", () => send("queue", { id: song.id })]]),
    ["Download", () => download(song)],
    ["Save to playlist", () => saveMenu(song)],
    ...extra,
    ...(tab === "library" && pages.at(-1)?.kind === "downloads" ? [["Delete download", () => removeDownload(song)]] : []),
    ["Share", () => copy("https://music.youtube.com/watch?v=" + encodeURIComponent(song.id), "Link copied")],
    ...(song.album_id ? [["Go to album", () => open("album", song.album_id, "Album")]] : []),
    ...(song.artist_id ? [["Go to artist", () => open("artist", song.artist_id, song.artists)]] : []),
  ];
  const buttons = choices.map(([label, run]) => {
    const button = node("button", "choice");
    button.type = "button";
    const on = (label === "Like" && rating === "like") || (label === "Dislike" && rating === "dislike");
    if (label === "Like" || label === "Dislike") button.setAttribute("aria-pressed", String(on));
    if (label === "Like") button.dataset.like = "";
    if (label.startsWith("Go to")) button.dataset.go = ""; // Pin to Speed dial goes above these
    button.append(icon(MENU_ICONS[label] || ""), node("span", "", on ? label + "d" : label));
    button.addEventListener("click", () => {
      $("menu").close();
      run();
    });
    return button;
  });
  // As the phone app: the three used most as tiles, the rest as a list.
  const quick = node("div", "quick");
  // A wide screen has one plain list, in the order above.
  if (!wide) quick.append(...buttons.filter((_, i) => ["Play next", "Save to playlist", "Share"].includes(choices[i][0])));
  menu(song.title, [...(song.artists ? [node("p", "hint", song.artists)] : []), quick, ...buttons.filter((b) => b.parentNode !== quick)]);
}

const MENU_ICONS = {
  "Add to queue": "M3 6h13v2H3zm0 5h13v2H3zm0 5h9v2H3zm15-5l5 3.5-5 3.5z",
  "Play next": "M3 6h13v2H3zm0 5h9v2H3zm0 5h9v2H3zm12-5l6 4-6 4z",
  "Remove from playlist": "M5 11h14v2H5z",
  "Remove from queue": "M5 11h14v2H5z",
  "Pin to Speed dial": "M8 3h8v2h-1v6l3 3v2h-5v6h-2v-6H6v-2l3-3V5H8z",
  "Unpin from Speed dial": "M8 3h8v2h-1v6l3 3v2h-5v6h-2v-6H6v-2l3-3V5H8z",
  Share: "M18 2a3 3 0 1 1-2.4 4.8L8.9 10.6a3 3 0 0 1 0 2.8l6.7 3.8a3 3 0 1 1-1 1.7l-6.7-3.8a3 3 0 1 1 0-6.2l6.7-3.8A3 3 0 0 1 18 2z",
  "Start mix": "M12 10a2 2 0 1 1 0 4 2 2 0 0 1 0-4zM6.3 6.3l1.4 1.4a6 6 0 0 0 0 8.6l-1.4 1.4a8 8 0 0 1 0-11.4zm11.4 0a8 8 0 0 1 0 11.4l-1.4-1.4a6 6 0 0 0 0-8.6z",
  "Save to playlist": "M3 6h12v2H3zm0 5h12v2H3zm0 5h8v2H3zm14-3h2v3h3v2h-3v3h-2v-3h-3v-2h3z",
  Like: "M12 21l-1.5-1.3C5.4 15.1 2 12 2 8.3 2 5.3 4.4 3 7.5 3c1.7 0 3.4.8 4.5 2.1C13.1 3.8 14.8 3 16.5 3 19.6 3 22 5.3 22 8.3c0 3.7-3.4 6.8-8.5 11.4z",
  Dislike: "M2 3h4v11H2zm6 0h11l3 9v3h-8l1 6-2 1-5-8z",
  Download: "M11 3h2v10l3.5-3.5 1.4 1.4L12 16.8 6.1 10.9l1.4-1.4L11 13zM4 19h16v2H4z",
  "Go to artist": "M12 3a5 5 0 1 1 0 10 5 5 0 0 1 0-10zM3 21c0-4 4-6 9-6s9 2 9 6z",
  "Go to album": "M12 2a10 10 0 1 1 0 20 10 10 0 0 1 0-20zm0 2a8 8 0 1 0 0 16 8 8 0 0 0 0-16zm0 5a3 3 0 1 1 0 6 3 3 0 0 1 0-6z",
};

function menu(title, content) {
  say("");
  $("menu-title").textContent = title;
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

async function saveMenu(song) {
  menu("Save to playlist", []);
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
    menu("Save to playlist", [create, ...playlists.map((list) => {
      const button = node("button", "choice", list.title);
      button.type = "button";
      button.addEventListener("click", async () => {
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

async function newPlaylist(song) {
  const title = await ask("Name of the new playlist", "Create", "");
  if (!title) return;
  if (await send("playlist/create", { title, song: song?.id })) {
    say("Made " + title);
    sidebar();
    if (!$("v-library").hidden) library();
  }
}

function action(label, run) {
  const button = node("button", "chip", label);
  button.type = "button";
  button.addEventListener("click", run);
  return button;
}

// Buttons that keep something in the library, or let it go. YouTube Music's page
// doesn't say here which it is, so both are offered.
function libraryActions(labels, path, body) {
  if (!signedIn) return [];
  return labels.map((label, i) => action(label, async () => {
    say("Saving…");
    if (await send(path, { ...body, on: i === 0 })) say("Done");
  }));
}

// An album's or playlist's buttons, and what its songs' menus add.
function listActions(data) {
  const download = action("Download all", () => send("download_list", { ids: data.tracks.map((s) => s.id), title: data.title, id: data.id, album: data.album }));
  if (!data.owned) return [[download], () => []];
  const change = async (path, body) => {
    say("Saving…");
    if (await send("playlist/" + path, { id: data.id, ...body })) {
      say("Saved");
      page();
      sidebar();
    }
  };
  const buttons = [
    download,
    action("Rename", async () => {
      const title = await ask("New name", "Rename", data.title);
      if (title) change("rename", { title, description: data.description || "" });
    }),
    action("Delete playlist", async () => {
      if (!(await ask("Delete " + data.title + " from your YouTube Music account?", "Delete"))) return;
      if (await send("playlist/delete", { id: data.id })) {
        sidebar();
        history.back();
      }
    }),
  ];
  const songs = data.tracks;
  return [buttons, (song, i) => [
    ["Remove from playlist", () => change("remove", { song: song.id, set_id: song.set_id || "" })],
    ...(song.set_id && i > 0 ? [["Move up", () => change("move", { set_id: song.set_id, before: songs[i - 1].set_id })]] : []),
    ...(song.set_id && i < songs.length - 1 ? [["Move down", () => change("move", { set_id: song.set_id, before: songs[i + 2]?.set_id ?? null })]] : []),
  ]];
}

async function rate(id, rating) {
  const before = ratings.get(id);
  ratings.set(id, rating);
  rated();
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
  for (const button of document.querySelectorAll(".songs li:not([data-queued]) > [data-vote='like']")) {
    button.parentElement.classList.toggle("current", button.dataset.song === state?.track?.id);
  }
}

function rated() {
  markPlaying();
  for (const button of document.querySelectorAll("[data-vote]")) button.setAttribute("aria-pressed", String(ratings.get(button.dataset.song) === button.dataset.vote));
  const rating = ratings.get(state?.track?.id);
  for (const button of document.querySelectorAll("#like, [data-rate='like']")) button.setAttribute("aria-pressed", String(rating === "like"));
  for (const button of document.querySelectorAll("#dislike, [data-rate='dislike']")) button.setAttribute("aria-pressed", String(rating === "dislike"));
}

function songRows(tracks, extra = () => []) {
  // Liked Music's songs are liked, though the server has only heard of those rated or played.
  if (pages.at(-1)?.id === "LM") for (const song of tracks) if (!ratings.has(song.id)) ratings.set(song.id, "like");
  loadRatings();
  return tracks.map((song, i) => row(song, () => play(song.id), () => songMenu(song, extra(song, i), false, true)));
}

const tapItem = (item) => () => (item.kind === "song" ? send("radio", { id: item.id }) : open(item.kind, item.id, item.title));

function itemRows(items) {
  return items.map((item) => row({ id: item.id, title: item.title, artists: item.subtitle, round: item.kind === "artist" }, tapItem(item)));
}

function shelf({ title, items, moods, rows, speed_dial, strapline }) {
  const section = node("section", "shelf");
  const head = node("div", "shelf-head");
  const list = node("ul", moods ? "moods" : speed_dial ? "cards dial" : rows ? "cards songs-grid" : "cards");
  head.append(node("h2", "", title));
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
      arrow.addEventListener("click", () => list.scrollBy({ left: way * list.clientWidth, behavior: "smooth" }));
      head.append(arrow);
    }
    list.append(...items.map((item) => {
      const entry = node("li", "");
      const button = node("button", "card");
      button.type = "button";
      const image = node("img", item.kind === "artist" ? "round-art" : "");
      image.src = cover(item.id);
      image.alt = "";
      image.loading = "lazy";
      button.append(image, node("span", "name", item.title), node("span", "by", [item.subtitle, plays(item.plays)].filter(Boolean).join(" • ")));
      button.addEventListener("click", tapItem(item));
      entry.append(button);
      if (item.kind === "song") {
        const more = node("button", "act card-more");
        more.type = "button";
        more.setAttribute("aria-label", "More for " + item.title);
        more.append(icon(MORE));
        more.addEventListener("click", () => songMenu({ id: item.id, title: item.title }));
        entry.append(more);
      }
      return entry;
    }));
  }
  if (strapline) section.append(node("p", "strapline", strapline));
  section.append(head, list);
  return section;
}

// A long playlist's later pages, added as the player gets them.
async function rest(data, list, load) {
  let done = false;
  while (!done && load === loads) {
    await new Promise((resolve) => setTimeout(resolve, 1000));
    try {
      const next = await api("playlist_more?load=" + data.more + "&from=" + (data.tracks.length - data.first));
      if (load !== loads) return;
      done = next.done;
      const before = data.tracks.length;
      data.tracks.push(...next.tracks);
      const [, extra] = listActions(data);
      list.append(...songRows(next.tracks, (song, i) => extra(song, before + i)));
    } catch (error) {
      return say(error.message, 8000);
    }
  }
}

// Home and Explore, fetched once until the account changes.
const turns = {}; // the latest request for each, so a late reply is dropped
async function feed(name, params) {
  const box = $(name);
  // `params`: a mood chip's page of Home. "" is plain Home again.
  if (params === undefined && box.childElementCount) return;
  const turn = (turns[name] = (turns[name] || 0) + 1);
  say("");
  const chips = box.querySelector(":scope > .chips");
  const old = [...box.children].filter((child) => !child.matches(".cards"));
  const waiting = skeletonList("cards");
  box.replaceChildren(...(chips ? [chips] : []), waiting);
  try {
    const query = params ? "?params=" + encodeURIComponent(params) : "";
    const data = await api(name === "explore" ? "home?explore=1" : "home" + query);
    if (turn !== turns[name]) return;
    say(data.sections.length ? "" : "Nothing here yet.", 0);
    box.replaceChildren(...(data.chips?.length ? [moodChips(data.chips)] : []), ...data.sections.map(shelf));
    // The rest of Home, a page at a time, as the app loads it further down.
    for (let more = data.more, pages = 0; more && pages < 6 && turn === turns[name]; pages++) {
      const next = await api("home?more=" + encodeURIComponent(more)).catch(() => null);
      if (!next || turn !== turns[name]) break;
      box.append(...next.sections.map(shelf));
      more = next.more;
    }
  } catch (error) {
    if (turn !== turns[name]) return;
    box.replaceChildren(...old);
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
  pages.push({ kind, id, title });
  view("page");
  remember();
  page();
}

// Each place gone to is a history entry, so the phone's Back returns to the one before.
// (A dialog closes on Back by itself.)
function remember() {
  history.pushState({ tab, pages: pages.slice() }, "");
}

async function page() {
  const { kind, id, title } = pages[pages.length - 1];
  const load = ++loads;
  $("page-title").textContent = title;
  // An artist page moves the buttons under its banner.
  $("page").before($("page-actions"));
  $("v-page").classList.remove("artist");
  $("page").replaceChildren(skeletonList(kind === "artist" || kind === "mood" || kind === "newreleases" ? "cards" : "songs"));
  $("page-actions").replaceChildren();
  say("");
  try {
    moodTitle = title;
    const data = await api(kind === "history" || kind === "downloads" ? kind : kind + "?id=" + encodeURIComponent(id));
    if (load !== loads) return;
    $("page-title").textContent = data.title || title;
    if (data.sections) {
      say(data.sections.length ? "" : "Nothing here yet.", 0);
      $("page").replaceChildren(...data.sections.map(shelf));
      if (kind === "artist") artistPage(data, id);
    } else {
      say(data.tracks.length ? "" : "No songs here.", 0);
      const list = node("ul", "songs");
      const [buttons, extra] = (kind === "album" || kind === "playlist") && data.tracks.length ? listActions(data) : [[], undefined];
      const keep = (kind === "album" || kind === "playlist") && !data.owned ? libraryActions(["Save to library", "Remove from library"], "save_library", { id, kind }) : [];
      $("page-actions").replaceChildren(...buttons, ...keep);
      list.append(...songRows(data.tracks, extra));
      $("page").replaceChildren(list);
      if (data.more) {
        data.first = data.tracks.length;
        rest(data, list, load);
      }
    }
  } catch (error) {
    if (load !== loads) return;
    $("page").replaceChildren();
    say(error.message, 8000);
  }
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
  const count = data.monthly ? compact.format(data.monthly) + " monthly audience" : data.subscribers ? compact.format(data.subscribers) + " subscribers" : "";
  head.append(node("p", "hero-name", data.title), node("p", "hint", count));
  $("page").prepend(head);
  $("v-page").classList.add("artist");
  if (songs.length) {
    const section = node("section", "shelf");
    const list = node("ul", "songs");
    list.append(...songRows(songs));
    section.append(node("h2", "", top.title), list);
    head.nextElementSibling.replaceWith(section);
  }
  const start = (at) => send("play", { id: songs[at].id });
  const buttons = songs.length ? [
    action("Play", () => start(0)),
    action("Shuffle", async () => {
      if (await start(Math.floor(Math.random() * songs.length))) send("shuffle", {});
    }),
    action("Radio", () => send("radio", { id: songs[0].id })),
  ] : [];
  buttons[0]?.classList.add("primary");
  $("page-actions").replaceChildren(...buttons, ...libraryActions(["Subscribe", "Unsubscribe"], "subscribe", { id }));
  head.after($("page-actions"));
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
    box.append(node("h2", "", "Top result"), card);
    parts.push(box);
  }
  if (data.tracks.length) {
    const box = node("section", "top-songs");
    const list = node("ul", "songs");
    list.append(...songRows(data.tracks));
    box.append(node("h2", "", "Songs"), list);
    parts.push(box);
  }
  for (const [title, items] of [["Artists", data.artists], ["Albums", data.albums], ["Playlists", data.playlists]]) {
    if (items.length) parts.push(shelf({ title, items }));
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
  if (!$("playlists").childElementCount) $("playlists").replaceChildren(...skeletons());
  try {
    const { playlists } = await api("library");
    say(playlists.length ? "" : "No playlists yet.", 0);
    // Unchanged rows stay, or they would arrive a second time.
    const key = JSON.stringify(playlists);
    if ($("playlists").dataset.key !== key || !$("playlists").querySelector(".song")) {
      $("playlists").dataset.key = key;
      $("playlists").replaceChildren(...playlists.map((list) => row({ id: list.id, title: list.title, artists: list.subtitle }, () => open("playlist", list.id, list.title))));
    }
  } catch (error) {
    for (const item of $("playlists").querySelectorAll(".skeleton")) item.remove();
    say(error.message, 8000);
  }
}

// The account's playlists, down the side on a wide screen.
async function sidebar() {
  $("side-lists").hidden = !signedIn;
  if (!signedIn) return $("side-playlists").replaceChildren();
  try {
    const { playlists } = await api("library");
    $("side-playlists").replaceChildren(...playlists.map((list) => row({ id: list.id, title: list.title, artists: list.subtitle }, () => open("playlist", list.id, list.title))));
  } catch {
    // Library says what went wrong when it's opened.
  }
}

function applySettings(next) {
  settings = next;
  for (const box of document.querySelectorAll("[data-setting]")) {
    const value = settings[box.dataset.setting];
    if (box.type === "checkbox") box.checked = Boolean(value);
    else box.value = String(value);
  }
  for (const out of document.querySelectorAll("[data-out]")) out.textContent = settings[out.dataset.out];
  if (!$("preset").length) $("preset").append(...settings.presets.map((name) => new Option(name)), new Option("Custom", ""));
  $("preset").value = settings.preset || "";
  for (const slider of document.querySelectorAll("[data-band]")) slider.value = settings.eq[slider.dataset.band];
  for (const box of $("v-settings").querySelectorAll("[data-wait]")) box.disabled = false;
  $("lyrics-toggle").hidden = settings.lyrics === false;
  if (settings.lyrics === false) showLyrics(false);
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
  $("lyric-tools").hidden = !on;
  $("cover").hidden = on;
  $("lyrics-toggle").setAttribute("aria-pressed", String(on));
  if (on) {
    lyrics = null; // opening again retries a failed fetch
    follow();
  }
}

// The line's text with each timed word in its own span, the gaps between kept as they are.
function lyricLine(line) {
  const p = node("p", "");
  const text = line.text || "♪";
  let done = 0;
  for (const [start, end, word] of line.words || []) {
    const at = word.trim() ? text.indexOf(word.trim(), done) : -1;
    if (at < 0) continue;
    const span = node("span", "", word.trim());
    span.dataset.start = start;
    span.dataset.end = end;
    p.append(text.slice(done, at), span);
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

// The line being sung, scrolled to the middle.
function markLine(position) {
  const at = lyrics.lines.findLastIndex((line) => line.time !== null && line.time + (lyrics.offset || 0) <= position);
  const now = $("lyrics").children[at];
  if (now && !now.classList.contains("now")) {
    $("lyrics").querySelector(".now")?.classList.remove("now");
    now.classList.add("now");
    $("lyrics").scrollTop = now.offsetTop - $("lyrics").clientHeight / 2;
  }
}

// Each frame, carried on from the last poll: the sweep fills every word over its own length.
function sweep() {
  requestAnimationFrame(sweep);
  if (!lyrics?.synced || $("lyrics").hidden || !state?.playing) return;
  const position = state.position + Math.min(1.5, (performance.now() - heard) / 1000);
  markLine(position);
  const at = position - (lyrics.offset || 0);
  for (const span of $("lyrics").querySelectorAll(".now span")) {
    const { start, end } = span.dataset;
    const done = Math.max(0, Math.min(1, (at - start) / Math.max(0.05, end - start)));
    span.style.setProperty("--sung", (done * 100).toFixed(1) + "%");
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
    if (!again) $("lyrics").scrollTop = 0;
  }
  if (lyrics.synced) markLine(state.position);
}

async function outputs(change) {
  try {
    const data = await api("outputs", change);
    // Left alone while its list is open.
    if (document.activeElement !== $("output")) {
      $("output").replaceChildren(...data.list.map((o) => new Option(o.kind === "local" ? o.name : o.name + " (" + o.kind + ")", o.key, false, o.key === data.current)));
      if (data.current && !data.list.some((o) => o.key === data.current)) $("output").append(new Option("Saved speaker (not found yet)", data.current, true, true));
    }
    const now = data.list.find((o) => o.key === data.current) || data.list[0];
    $("bar-output").title = "Audio output: " + now.name;
    $("output-state").textContent = data.state === "connecting" ? "Connecting…" : data.state === "failed" ? data.error : "";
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
    if (!$("fm-link").hidden) account();
  }
}, 4000);

function view(name) {
  $("queue").classList.remove("settled"); // navigating plays the cascade again
  if (name !== "page") {
    tab = name;
    pages = [];
    loads++;
  }
  for (const section of document.querySelectorAll("main > section")) section.hidden = section.id !== "v-" + name;
  for (const button of document.querySelectorAll("[data-view]")) button.toggleAttribute("aria-current", button.dataset.view === tab);
  scrollTo(0, 0);
  document.querySelector("main").scrollTo(0, 0);
}

function select(name) {
  view(name);
  say("");
  if (name === "home" || name === "explore") feed(name);
  if (name === "library") library();
  if (name === "local") local();
  if (name === "search" && !$("results").childElementCount && !$("results-all").childElementCount) drawSuggestions(recent(), "");
  if (name === "transfer") {
    shownTransfer = "";
    transfer();
  }
  if (name === "settings") {
    $("set-q").value = "";
    category();
    loadSettings();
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
    $("results-all").replaceChildren(...(all ? rows : []));
  } catch (error) {
    if (mine !== searches) return;
    $("results").replaceChildren();
    say(error.message, 8000);
  }
}

$("search").addEventListener("submit", (event) => {
  event.preventDefault();
  search();
});
for (const chip of document.querySelectorAll("[data-filter]")) {
  chip.addEventListener("click", () => {
    filter = chip.dataset.filter;
    for (const other of document.querySelectorAll("[data-filter]")) other.setAttribute("aria-pressed", String(other === chip));
    search();
  });
}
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
// The part already typed, then what the search adds in bold; the arrow puts it in the box.
function suggestion(text, typed) {
  const row = node("div", "sug-row");
  const button = node("button", "");
  button.type = "button";
  button.insertAdjacentHTML("afterbegin", '<svg viewBox="0 0 24 24" aria-hidden="true"><use href="#i-search"/></svg>');
  const start = typed && text.toLowerCase().startsWith(typed.toLowerCase()) ? typed.length : 0;
  const label = node("span", "", text.slice(0, start));
  label.append(node("b", "", text.slice(start)));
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
for (const slider of document.querySelectorAll("[data-band]")) {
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
  if (!localTracks) {
    try {
      localTracks = (await api("local")).tracks;
    } catch (error) {
      return say(error.message, 8000);
    }
  }
  $("local-note").textContent = localTracks.length
    ? localTracks.length + " songs. They play from your files when the source is on and YouTube Music has the same song."
    : "No songs yet. Put FLAC files in the hires folder of the Pi’s home folder and restart the player.";
  drawLocal();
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
    cover.addEventListener("error", () => cover.classList.add("blank"));
    const body = node("div", "local-body");
    const first = list[0].artist.split(";")[0].replace(/^\./, "");
    body.append(node("h2", "", album), node("p", "local-meta", first + " · " + list.length + (list.length === 1 ? " song" : " songs")));
    const ol = node("ol", "local-songs");
    list.forEach((t, i) => {
      const row = node("button", "local-row");
      row.type = "button";
      row.append(node("span", "n", String(i + 1)), node("span", "t", t.title), node("span", "q", t.quality.replace("FLAC ", "").replace("-bit/", "/").replace(" kHz", "")), node("span", "d", minutes(Number(t.duration))));
      row.addEventListener("click", () => playLocal(t));
      const li = node("li", "");
      li.append(row);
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
      const test = node("button", "pill quiet", "Test");
      test.type = "button";
      test.addEventListener("click", async () => {
        say("Trying " + s.name + "…");
        say((await send("sources", { id: s.id, test: true })) ? s.name + " answers." : "");
      });
      const remove = node("button", "pill quiet", "Remove");
      remove.type = "button";
      remove.addEventListener("click", () => sources("sources", { id: s.id, remove: true }));
      li.append(label, on, test, remove);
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
$("back").addEventListener("click", () => history.back());
addEventListener("popstate", ({ state: place }) => {
  if (!place) return;
  for (const dialog of document.querySelectorAll("dialog[open]")) dialog.close();
  say("");
  if (!place.pages.length) {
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
$("more").addEventListener("click", () => songMenu(state.track, [], true));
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
  $("bar-output").title = "Audio output: " + now.name;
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
  const plain = (s) => s.toLowerCase().replace(/\(.*?\)|\[.*?\]/g, "").replace(/[^a-z0-9]+/g, " ").trim();
  const artist = plain(t.artists.split(",")[0]);
  // Which codec plays decides the row ticked; the other is one tap away (Opus falls back to AAC where a song has none).
  const opus = /opus/i.test(state.quality?.text || "");
  const list = [
    { id: t.id, codec: "opus", label: "YouTube Music · Opus" + (opus ? text.replace(/^ · opus/i, "") : ""), active: opus },
    { id: t.id, codec: "aac", label: "YouTube Music · AAC" + (opus ? "" : text.replace(/^ · aac/i, "")), active: !opus },
  ];
  for (const l of localTracks || []) {
    if (plain(l.title) !== plain(t.title) || !plain(l.artist.replace(/;/g, " ").replace(/(^| )\./g, "$1")).includes(artist)) continue;
    list.push({ id: "local-" + l.id, yt: t.id, label: "My FLAC files · " + l.quality.replace("-bit/", "-bit · ") + " (" + clock(Number(l.duration)) + ", YouTube " + clock(state.duration) + ")", active: false });
  }
  return list;
}
for (const badge of [$("mini-quality"), $("now-quality")]) badge.addEventListener("click", (event) => {
  const list = versions();
  if (list.length < 2) return;
  event.stopPropagation();
  menu("Audio quality", list.map((v) => {
    const button = node("button", "choice", v.label);
    button.type = "button";
    button.setAttribute("aria-pressed", String(v.active));
    button.addEventListener("click", async () => {
      $("menu").close();
      if (v.active) return;
      const from = state.track.id;
      if (await send("swap", { id: v.id, position: state.position, codec: v.codec })) swapped = v.yt ? { yt: v.yt, local: v.id } : swapped?.yt === v.id ? null : swapped;
      else if (from) say("Could not change the version.", 6000);
    });
    return button;
  }));
});
for (const button of [$("bar-output"), $("now-output")]) button.addEventListener("click", async () => {
  try {
    const data = await api("outputs");
    barOutput(data);
    const items = data.list.map((o) => {
      const button = node("button", "choice out", o.kind === "local" ? o.name : o.name + " (" + o.kind + ")");
      button.type = "button";
      button.setAttribute("aria-pressed", String(o.key === data.current));
      button.addEventListener("click", () => {
        $("menu").close();
        outputs({ output: o.key });
        $("bar-output").title = "Audio output: " + o.name;
      });
      return button;
    });
    // Bit-perfect: everything that changes the samples off (and the song plays straight to a USB DAC).
    const neutral = { crossfeed: 0, mono: false, balance: 0, equalizer: false, reverb: 0, normalize: false, speed: 1, pitch: 0 };
    const exact = Object.entries(neutral).every(([k, v]) => settings[k] === v);
    const bit = node("button", "choice bit", "");
    bit.type = "button";
    bit.setAttribute("role", "switch");
    bit.setAttribute("aria-checked", String(exact));
    const text = node("span", "bit-text", "");
    text.append(node("b", "", "Bit-perfect"), node("small", "", "Crossfeed, equalizer, reverb, speed and normalization off, so the DAC gets the file's own samples. Switch off to get your settings back."));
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
    // Only a song from the files can be exact: YouTube's is lossy, so there is nothing to switch.
    if (state.quality?.lossless) items.push(bit);
    menu("Audio output", items);
    // Above the player bar, its right edge on the button: the bar stays in view.
    const box = $("bar-output").getBoundingClientRect(), pop = $("menu");
    if (!phone.matches) {
      pop.style.top = Math.max(8, box.top - pop.offsetHeight - 8) + "px";
      pop.style.left = Math.max(8, Math.min(box.right - pop.offsetWidth, innerWidth - pop.offsetWidth - 8)) + "px";
    }
  } catch (error) {
    say(error.message, 8000);
  }
});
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
  if (pages.length) return page();
  if (tab === "search") return search();
  if (tab === "home" || tab === "explore") $(tab).replaceChildren();
  select(tab);
  sidebar();
});
// The red part of the bar's line: what has played.
function played() {
  const bar = $("mini-seek");
  bar.style.setProperty("--played", (100 * Number(bar.value)) / (Number(bar.max) || 1) + "%");
}

$("burger").addEventListener("click", () => document.body.classList.toggle("collapsed"));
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
  $(id).addEventListener("change", (event) => event.target.blur());
}
// iOS Safari shows :active (the buttons' press light) only with a touch listener.
document.addEventListener("touchstart", () => {}, { passive: true });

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
$("new-playlist").addEventListener("click", () => newPlaylist());
$("ask-no").addEventListener("click", () => $("ask").close());

// Settings, as ytm-rs: categories beside the one picked. A phone shows the list first.
const phone = matchMedia("(max-width: 720px)");
let picked = "account";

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
  $("jam-members").replaceChildren(...room.members.map((m) => node("li", "", m.name + (m.host ? " (host)" : "") + (m.you ? " (this player)" : ""))));
  $("jam-host").hidden = !room.host;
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

// The page takes its colour from the cover: the browser's work, not the Pi's.
$("mini-cover").addEventListener("load", () => {
  const pixel = document.createElement("canvas").getContext("2d", { willReadFrequently: true });
  pixel.canvas.width = pixel.canvas.height = 1;
  pixel.drawImage($("mini-cover"), 0, 0, 1, 1);
  const [r, g, b] = pixel.getImageData(0, 0, 1, 1).data;
  document.documentElement.style.setProperty("--tint", `rgb(${r} ${g} ${b})`);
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

history.replaceState({ tab: "home", pages: [] }, "");
loadSettings();
feed("home");
poll();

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
