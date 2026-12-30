// Social features. Loaded after app.js, whose functions and globals it shares.
"use strict";

(() => {
  let hideDislike = false;
  let scale = 1;
  let noticed = null;
  // Wide windows: Now playing sits above the player bar, with its panels in tabs.
  const wide = matchMedia("(min-width: 900px)");
  let tab = "queue";
  let shownSong = null;

  function button(label, run, className = "chip") {
    const el = node("button", className, label);
    el.type = "button";
    el.addEventListener("click", run);
    return el;
  }

  // The sheet's content for one song's panel; `draw` fills it once the answer is in.
  async function panel(title, path, draw) {
    const box = node("div", "");
    if (!wide.matches) menu(title, [box]);
    else if (tab === path) $("now-pane").replaceChildren(box);
    else return;
    say("Loading…");
    try {
      const data = await api(path);
      if (!box.isConnected) return;
      say("");
      draw(box, data);
    } catch (error) {
      if (box.isConnected) say(error.message, 8000);
    }
  }

  // A text box and its button; `done` runs once YouTube has taken it.
  function composer(label, path, params, done) {
    const form = node("form", "panel");
    const words = node("textarea", "");
    words.rows = 2;
    words.required = true;
    words.setAttribute("aria-label", label);
    words.placeholder = label;
    const post = node("button", "chip", "Post");
    form.append(words, post);
    form.addEventListener("submit", async (event) => {
      event.preventDefault();
      post.disabled = true;
      try {
        say("Posting…");
        await api(path, { params, text: words.value });
        words.value = "";
        say("Posted");
        done?.();
      } catch (error) {
        say(error.message, 8000);
      }
      post.disabled = false;
    });
    return form;
  }

  function likeButton(c) {
    let liked = c.liked;
    const label = () => (liked ? "Liked " + (c.likes_liked || "") : "Like " + (c.likes || ""));
    const el = button(label(), async () => {
      const action = liked ? c.unlike : c.like;
      if (!action) return say("Sign in to like comments.");
      try {
        await api("comments/like", { action });
        liked = !liked;
        el.textContent = label();
        el.setAttribute("aria-pressed", String(liked));
      } catch (error) {
        say(error.message, 8000);
      }
    });
    el.setAttribute("aria-pressed", String(liked));
    return el;
  }

  // A page of comments, added where `spot` is, which it replaces.
  async function more(spot, token) {
    spot.disabled = true;
    say("Loading…");
    try {
      const data = await api("comments?token=" + encodeURIComponent(token));
      say("");
      spot.replaceWith(...data.items.map(comment));
    } catch (error) {
      spot.disabled = false;
      say(error.message, 8000);
    }
  }

  function comment(c) {
    let el;
    if (c.more) {
      el = button(c.label, () => more(el, c.more));
    } else {
      el = node("div", "");
      const who = [c.author, c.published, c.creator && "Creator", c.hearted && "♥"].filter(Boolean).join(" • ");
      const words = node("p", "", c.text);
      words.style.whiteSpace = "pre-wrap";
      words.style.overflowWrap = "anywhere";
      const actions = node("div", "chips");
      actions.append(likeButton(c));
      if (c.replies_token && c.replies && c.replies !== "0") {
        const open = button(c.replies + " replies", () => more(open, c.replies_token));
        actions.append(open);
      }
      if (c.reply_params) {
        const reply = button("Reply", () => {
          reply.disabled = true;
          actions.after(composer("Reply to " + c.author, "comments/reply", c.reply_params));
        });
        actions.append(reply);
      }
      el.append(node("p", "by", who), words, actions);
    }
    el.style.marginLeft = Math.min(c.depth, 2) * 24 + "px";
    el.style.marginTop = "12px";
    return el;
  }

  function comments() {
    panel("Comments", "comments", function draw(box, data) {
      if (data.off) return box.replaceChildren(node("p", "hint", "Comments are turned off for this song."));
      const list = node("div", "");
      list.append(...data.items.map(comment));
      if (!data.items.length) list.append(node("p", "hint", "No comments yet."));
      const head = node("div", "chips");
      ["Top", "Newest"].forEach((label, i) => {
        const token = data.sort?.[i];
        if (!token) return;
        head.append(button(label, async () => {
          say("Loading…");
          try {
            const next = await api("comments?token=" + encodeURIComponent(token));
            say("");
            // A sort's page may not repeat the box's key and the tokens.
            draw(box, { ...data, ...next });
          } catch (error) {
            say(error.message, 8000);
          }
        }));
      });
      box.replaceChildren(
        ...(data.count ? [node("p", "label", data.count)] : []),
        head,
        ...(data.create && signedIn ? [composer("Add a comment", "comments/post", data.create, comments)] : []),
        list,
      );
    });
  }

  function related() {
    panel("Related", "related", (box, { sections }) => {
      box.replaceChildren(...(sections.length ? sections.map(shelf) : [node("p", "hint", "Nothing related.")]));
      // The page a card opens is under this sheet.
      box.addEventListener("click", (event) => {
        if (event.target.closest(".card, .song")) $("menu").close();
      });
    });
  }

  function info() {
    const song = state?.track;
    if (!song) return;
    panel("Song info", "credits", (box, { credits }) => {
      const rows = [["Title", song.title], ["Artists", song.artists], ["Album", song.album], ["Length", song.duration && clock(song.duration)]];
      rows.push(...credits.map((c) => [c.role, c.names.join(", ")]));
      playsOf(song.id, box);
      uploadedOn(song.id, box);
      box.replaceChildren(...rows.filter(([, value]) => value).flatMap(([role, value]) => [node("p", "label", role), node("p", "", value)]));
      if (!credits.length) box.append(node("p", "hint", "YouTube Music has no credits for this one."));
    });
  }

  // Up next beside the page, as the app's drawer; a phone has the Queue page instead.
  let drawer = localStorage.getItem("drawer") === "1";
  const inNow = () => $("now").open && wide.matches;

  // There is one queue list: it goes to whichever place shows it.
  function seatQueue() {
    const seat = inNow() && tab === "queue" ? $("now-upnext") : phone.matches || !$("v-queue").hidden ? $("v-queue") : $("drawer");
    if ($("queue-box").parentNode === seat) return;
    // A still copy stays where the list was, for as long as that slides away.
    if (drawer && !phone.matches) {
      const copy = $("queue-box").cloneNode(true);
      const place = $("queue-box").parentNode;
      const { scrollTop } = $("queue");
      copy.inert = true;
      for (const el of [copy, ...copy.querySelectorAll("[id]")]) el.removeAttribute("id");
      copy.querySelector(".songs").classList.add("settled");
      place.append(copy);
      copy.querySelector(".songs").scrollTop = scrollTop;
      setTimeout(() => copy.remove(), 300);
    }
    seat.append($("queue-box"));
    showCurrent();
  }

  // The bar's Lyrics and Queue buttons stay lit, with their dot, while their panel is up.
  function lit() {
    $("bar-lyrics").setAttribute("aria-pressed", String(inNow() && tab === "lyrics"));
    $("bar-queue").setAttribute("aria-pressed", String(inNow() ? tab === "queue" : drawer && !phone.matches));
  }

  // Under Now playing it stays as it was: that covers it.
  function setDrawer(on) {
    drawer = on;
    localStorage.setItem("drawer", on ? "1" : "0");
    placeDrawer();
  }
  function placeDrawer() {
    seatQueue();
    document.body.classList.toggle("drawer", drawer && !phone.matches);
    $("drawer").inert = !drawer || phone.matches || inNow();
    lit();
  }
  phone.addEventListener("change", placeDrawer);
  $("queue-close").addEventListener("click", () => {
    setDrawer(false);
    $("bar-queue").focus();
  });

  // The cover glides between its column and the middle, where it stands alone (src/ui/nowplaying.rs).
  function alone(on) {
    if ($("now").classList.contains("alone") === on) return;
    const parts = [...$("now").querySelectorAll(":scope > :is(#cover-play, .words.big, .actions, .volume)")].filter((el) => el.checkVisibility());
    const from = parts.map((el) => el.getBoundingClientRect());
    $("now").classList.toggle("alone", on);
    if (still()) return;
    parts.forEach((el, i) => {
      const to = el.getBoundingClientRect();
      const by = from[i].width / to.width;
      el.animate([{ transformOrigin: "0 0", transform: "translate(" + (from[i].left - to.left) + "px, " + (from[i].top - to.top) + "px) scale(" + (el.id === "cover-play" ? by : 1) + ")" }, { transformOrigin: "0 0", transform: "none" }], { duration: 293, easing: "cubic-bezier(.45, 0, .55, 1)" });
    });
  }

  // Without lyrics there is nothing to put beside the cover.
  function seatCover() {
    if (wide.matches && $("now").checkVisibility()) alone(tab === "art" || (tab === "lyrics" && $("lyrics").classList.contains("none")));
  }
  new MutationObserver(seatCover).observe($("lyrics"), { attributeFilter: ["class"] });

  function showTab(name) {
    tab = name === "lyrics" && settings.lyrics === false ? "queue" : name;
    if (wide.matches) lit();
    for (const chip of $("now-tabs").children) chip.setAttribute("aria-pressed", String(chip.dataset.tab === tab));
    $("now-tabs").querySelector('[data-tab="lyrics"]').hidden = settings.lyrics === false;
    say("");
    showLyrics(tab === "lyrics");
    seatCover();
    $("now-upnext").hidden = tab !== "queue";
    $("now-pane").hidden = ["queue", "lyrics", "art"].includes(tab);
    $("now-pane").replaceChildren();
    $("now-pane").scrollTop = 0;
    seatQueue();
    ({ comments, related, credits: info })[tab]?.();
  }

  // The panel of `name`, or with it up already the cover alone.
  function flip(name) {
    const next = name === tab ? "art" : name;
    if (name === "queue") setDrawer(next === "queue");
    showTab(next);
  }

  // `name` is the tab a bar button asks for. Phones keep the modal.
  function openNow(name) {
    if (!state?.track) return; // the bar stays when nothing plays
    if (!wide.matches) return $("now").showModal();
    if ($("now").open) return name ? flip(name) : $("now").close();
    $("now").show();
    // After the slide's first frame: moving the list and freezing the page inside it made that frame late.
    requestAnimationFrame(() => {
      for (const el of document.querySelectorAll("main, .side, #drawer")) el.inert = true;
      // Opened without asking for a panel: always Up next, not whatever was last.
      showTab(name || "queue");
    });
  }

  for (const id of ["open", "bar-expand"]) $(id).addEventListener("click", () => openNow());
  // The bar opens Now playing wherever it is tapped, not only on the song's name.
  $("mini").addEventListener("click", (event) => {
    if (!event.target.closest("button, input, label")) openNow();
  });
  $("bar-lyrics").addEventListener("click", () => {
    openNow(wide.matches ? "lyrics" : undefined);
    if (!wide.matches && settings.lyrics !== false) showLyrics(true);
  });
  $("bar-queue").addEventListener("click", () => {
    if (inNow()) return flip("queue");
    if (!phone.matches) return setDrawer(!drawer);
    if (!$("v-queue").hidden) return history.back();
    select("queue");
    remember();
  });
  for (const chip of $("now-tabs").children) chip.addEventListener("click", () => flip(chip.dataset.tab));
  let lockTimer = 0;
  new MutationObserver(() => {
    // The page stays put until the panel has slid all the way down (.27 s).
    const root = document.documentElement;
    clearTimeout(lockTimer);
    if ($("now").open) root.classList.add("now-lock");
    else lockTimer = setTimeout(() => root.classList.remove("now-lock"), 300);
    $("bar-expand").setAttribute("aria-expanded", String($("now").open));
  }).observe($("now"), { attributes: true, attributeFilter: ["open"] });
  $("now").addEventListener("close", () => {
    if ($("now").open) return;
    for (const el of document.querySelectorAll("main, .side")) el.inert = false;
    // The list leaves the panel only after the panel is down: moved at once, the panel slid away emptied.
    // With the drawer there it is needed at once.
    if (drawer) placeDrawer();
    else setTimeout(() => $("now").open || placeDrawer(), 400);
    lit();
  });
  // Only a modal dialog closes on Escape by itself.
  addEventListener("keydown", (event) => {
    if (event.key === "Escape" && wide.matches && $("now").open && !$("menu").open && !$("ask").open) $("now").close();
  });
  wide.addEventListener("change", () => $("now").close());

  // Phones: they join the row under the song. Desktop has them as tabs.
  for (const [label, run] of [["Comments", comments], ["Related", related], ["Song info", info]]) {
    const chip = button(label, run);
    chip.classList.add("now-extra");
    $("more").before(chip);
  }

  // Settings.
  async function save(change) {
    try {
      say("");
      draw(await api("extras", change));
    } catch (error) {
      say(error.message, 8000);
      load();
    }
  }

  async function load() {
    try {
      draw(await api("extras"));
    } catch (error) {
      say(error.message, 8000);
    }
  }

  function toggle(title, hint, on, run) {
    const label = node("label", "switch");
    const words = node("span", "", title);
    words.append(node("small", "", hint));
    const input = node("input", "");
    input.type = "checkbox";
    input.checked = on;
    input.addEventListener("change", () => run(input.checked));
    label.append(words, input);
    return label;
  }

  function pick(title, options, value, run) {
    const label = node("label", "field", title);
    const select = node("select", "");
    select.append(...options.map(([v, name]) => new Option(name, v, false, String(v) === String(value))));
    select.addEventListener("change", () => run(select.value));
    label.append(select);
    return label;
  }

  function draw(data) {
    const { lyrics: words, proxy, sync } = data;
    hideDislike = data.hide_dislike;
    scale = words.scale;
    apply();

    const order = words.order.map(({ key, on }) => ({ key, on }));
    const sources = words.order.map((source, i) => {
      const line = toggle(source.name, source.sync, source.on, (on) => {
        order[i].on = on;
        save({ lyrics: { order } });
      });
      const up = button("Up", (event) => {
        event.preventDefault();
        [order[i - 1], order[i]] = [order[i], order[i - 1]];
        save({ lyrics: { order } });
      });
      up.setAttribute("aria-label", "Move " + source.name + " up");
      up.disabled = i === 0;
      const row = node("div", "switch");
      line.style.flex = "1";
      row.append(line, up);
      return row;
    });

    const address = node("input", "");
    address.type = "text";
    address.autocomplete = "off";
    address.placeholder = proxy.address || "socks5://user:password@host:port";
    const addressField = node("label", "field", "Proxy address (for Custom)");
    addressField.append(address);
    const mode = pick("Proxy", [["system", "Use the system’s"], ["off", "Off"], ["custom", "Custom"]], proxy.mode, () => {});
    const proxyMode = mode.querySelector("select");

    const file = node("input", "");
    file.type = "file";
    file.accept = "application/json,.json";
    file.addEventListener("change", async () => {
      try {
        const settings = JSON.parse(await file.files[0].text());
        draw(await api("import", settings));
        loadSettings();
        say("Settings imported");
      } catch (error) {
        say(error.message, 8000);
      }
    });
    const importField = node("label", "field", "Import settings");
    importField.append(file);
    const exportLink = node("a", "pill quiet", "Export settings");
    exportLink.href = "/api/export";
    exportLink.download = "aeri-settings.json";

    const links = sync.links.map((link) => {
      const panel = node("div", "panel");
      const status = sync.checking === link.key ? "Checking…" : link.error || (link.problem ? "Needs your attention in the Spotify transfer." : link.songs + " songs");
      const actions = node("div", "chips");
      const act = (label, change) => button(label, () => save({ sync: { key: link.key, ...change } }));
      actions.append(act("Check now", { do: "check" }));
      if (link.to_review) {
        actions.append(button("Review " + link.to_review, async () => {
          await save({ sync: { key: link.key, do: "review" } });
          select("transfer");
          remember();
        }));
      }
      actions.append(act("Stop syncing", { do: "unlink" }));
      panel.append(node("p", "name", link.name), node("p", "hint", status),
        toggle("Remove songs too", "When they leave the Spotify playlist", link.remove, (on) => save({ sync: { key: link.key, do: "remove", on } })), actions);
      return panel;
    });

    const percent = (v) => [v, Math.round(v * 100) + "%"];
    const seconds = [-3, -2, -1.5, -1, -0.5, -0.2, 0, 0.2, 0.5, 1, 1.5, 2, 3];
    if (!seconds.includes(words.offset)) seconds.push(words.offset);
    const used = (data.cache_used / 1048576).toFixed(0) + " MB used";
    const proxySave = node("div", "");
    proxySave.append(
      button("Save proxy", () => save({ proxy: { mode: proxyMode.value, url: address.value } }), "pill"),
      node("p", "hint", proxy.restart ? "Restart the player to use the new proxy." : ""),
    );
    const fill = (id, ...rows) => $(id).replaceChildren(...rows);
    fill("x-ratings",
      toggle("Dislike skips to the next track", "Advance after YouTube Music confirms the dislike.", data.skip_disliked, (on) => save({ skip_disliked: on })),
      toggle("Hide the Dislike button", "In the player and Now playing", data.hide_dislike, (on) => save({ hide_dislike: on })),
    );
    fill("x-lyrics",
      pick("Text size", [0.6, 0.8, 1, 1.2, 1.4, 1.6, 1.8].map(percent), words.scale, (v) => save({ lyrics: { scale: Number(v) } })),
      pick("Timing for all songs", seconds.sort((a, b) => a - b).map((s) => [s, (s > 0 ? "Later by " + s : s < 0 ? "Earlier by " + -s : "0") + " s"]), words.offset, (v) => save({ lyrics: { offset: Number(v) } })),
    );
    fill("x-sources", node("p", "hint", "Tried in this order. Switch one off to skip it; Now playing picks a different one for a single song."), ...sources);
    fill("x-sync",
      toggle("Keep new transfers in sync", "New songs on Spotify are added here too", data.sync_new, (on) => save({ sync_new: on })),
      pick("Check synced playlists", [[0, "Never on their own"], [1, "When the player starts"], [2, "Every 6 hours"]], sync.auto, (v) => save({ sync: { auto: Number(v) } })),
      ...links,
    );
    fill("x-network", mode, addressField, proxySave);
    fill("x-file", node("p", "hint", "Sign-ins, the proxy and the password are never in it."), exportLink, importField);
    fill("x-cache",
      toggle("Keep played songs on disk", used + ". Writes to the SD card.", data.audio_cache, (on) => save({ audio_cache: on })),
      pick("Size limit", data.cache_sizes.map((gb) => [gb, gb + " GB"]), data.audio_cache_gb, (gb) => save({ audio_cache_gb: Number(gb) })),
      button("Clear audio cache", () => save({ clear_cache: true }), "pill quiet"),
    );
    fill("x-history", toggle("Add to YouTube Music history", "Songs played here appear in your account’s history", data.report_plays, (on) => save({ report_plays: on })));
  }

  function apply() {
    for (const el of document.querySelectorAll("#dislike, [data-rate='dislike'], [data-vote='dislike']")) el.hidden = hideDislike;
    $("lyrics").style.fontSize = "calc(var(--lyric, 20px) * " + scale + ")";
  }

  const appSelect = select;
  select = (name) => {
    appSelect(name);
    seatQueue();
    if (name === "settings") load();
  };

  // As it was left.
  placeDrawer();

  const appShow = show;
  show = (next) => {
    appShow(next);
    const song = state?.track?.id;
    if (song !== shownSong) {
      shownSong = song;
      if (song && wide.matches && $("now").open && ["comments", "related", "credits"].includes(tab)) showTab(tab);
    }
    const social = next.social;
    if (!social) return;
    if (social.hide_dislike !== hideDislike || social.lyrics_scale !== scale) {
      hideDislike = social.hide_dislike;
      scale = social.lyrics_scale;
      apply();
    }
    const [n, text] = social.notice;
    // Not one from before the page was opened.
    if (noticed !== null && n !== noticed) say(text, 8000);
    noticed = n;
  };
})();
