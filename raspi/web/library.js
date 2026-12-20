// Library features. Loaded after app.js, whose functions and globals it shares.
(() => {
  let lib = {};
  let libTab = "playlists";
  let tabLoads = 0;

  const el = (html) => {
    const box = document.createElement("div");
    box.innerHTML = html;
    return box.firstElementChild;
  };

  // Library tabs. Liked and Songs are playlists, so they open as one.
  const tabs = el('<div class="chips" role="group" aria-label="Library"></div>');
  const shelfList = el('<ul class="songs" hidden></ul>');
  for (const [name, label] of [["playlists", "Playlists"], ["songs", "Songs"], ["liked", "Liked"], ["albums", "Albums"], ["artists", "Artists"], ["podcasts", "Podcasts"], ["uploads", "Uploads"]]) {
    const chip = action(label, () => {
      if (name === "songs") return open("playlist", "FEmusic_liked_videos", "Songs");
      if (name === "liked") return open("playlist", "LM", "Liked Music");
      libTab = name;
      tab_();
    });
    chip.dataset.lib = name;
    tabs.append(chip);
  }
  $("playlists-box").prepend(tabs);
  $("playlists-box").append(shelfList);

  async function tab_() {
    const mine = ++tabLoads;
    for (const chip of tabs.children) chip.setAttribute("aria-pressed", String(chip.dataset.lib === libTab));
    $("playlists").hidden = libTab !== "playlists";
    shelfList.hidden = libTab === "playlists";
    shelfList.replaceChildren();
    if (libTab === "playlists") return;
    say("");
    shelfList.replaceChildren(...skeletons());
    try {
      const data = await api("shelf?tab=" + libTab);
      if (mine !== tabLoads) return;
      const rows = data.tracks ? songRows(data.tracks) : itemRows(data.items);
      say(rows.length ? "" : "Nothing here yet.", 0);
      shelfList.replaceChildren(...rows);
    } catch (error) {
      if (mine !== tabLoads) return;
      shelfList.replaceChildren();
      say(error.message, 8000);
    }
  }

  const coreLibrary = library;
  library = async function () {
    await coreLibrary();
    if (signedIn && libTab !== "playlists") tab_();
  };

  // All new releases, from Explore.
  const showAll = action("Show all new releases", () => open("newreleases", "", "New albums and singles"));
  $("v-explore").insertBefore(showAll, $("explore"));

  // A page's extra buttons, and a playlist's suggested songs.
  async function pinButton(kind, id, add) {
    const { pinned } = await api("speeddial?kind=" + kind + "&id=" + encodeURIComponent(id));
    if (pinned === null) return;
    add(pinned ? "Unpin from Speed dial" : "Pin to Speed dial", async () => {
      say("Saving…");
      if (await send2("speeddial", { kind, id, pin: !pinned })) {
        say(pinned ? "Unpinned" : "Pinned");
        $("home").replaceChildren();
        return true;
      }
    });
  }

  async function send2(path, body) {
    try {
      await api(path, body);
      return true;
    } catch (error) {
      say(error.message, 8000);
      return false;
    }
  }

  function keepButton(id) {
    const liked = id === "LM";
    const on = liked ? lib.download_liked : lib.kept?.includes(id);
    const button = action("Keep downloaded", async () => {
      await change(liked ? { download_liked: !on } : { keep: id, on: !on });
      button.replaceWith(keepButton(id));
    });
    button.setAttribute("aria-pressed", String(Boolean(on)));
    return button;
  }

  async function suggestions(id, load, box) {
    const data = await api("suggestions?id=" + encodeURIComponent(id));
    if (load !== loads || !data.tracks) return;
    const list = node("ul", "songs");
    list.append(...songRows(data.tracks, (song) => [["Add to this playlist", async () => {
      say("Saving…");
      if (await send("add_to_playlist", { playlist: id, id: song.id })) page();
    }]]));
    const head = node("div", "shelf-head");
    head.append(node("h2", "", "Suggested songs"));
    if (data.more) {
      head.append(action("Refresh", () => {
        box.replaceChildren();
        suggestions(id, load, box).catch((error) => say(error.message, 8000));
      }));
    }
    box.replaceChildren(head, list);
  }

  const corePage = page;
  page = async function () {
    const { kind, id } = pages[pages.length - 1];
    const done = corePage();
    const load = loads;
    await done;
    if (load !== loads) return;
    const actions = $("page-actions");
    if (kind === "newreleases") {
      for (const list of $("page").querySelectorAll(".cards")) list.style.flexWrap = "wrap";
    }
    if (kind !== "playlist" && kind !== "album" && kind !== "artist") return;
    // These two are the library itself.
    const own = id === "LM" || id === "FEmusic_liked_videos";
    if (own) {
      for (const button of [...actions.children]) {
        if (button.textContent.endsWith("library")) button.remove();
      }
    }
    try {
      if (kind === "playlist" && signedIn && id !== "FEmusic_liked_videos") actions.append(keepButton(id));
      if (!own) {
        await pinButton(kind, id, (label, run) => {
          if (load === loads) actions.append(action(label, async () => { if (await run()) page(); }));
        });
      }
      if (kind === "playlist" && !own && load === loads) {
        const box = node("div", "shelf");
        $("page").append(box);
        await suggestions(id, load, box);
      }
    } catch (error) {
      if (load === loads) say(error.message, 8000);
    }
  };

  // Pin to Speed dial in a song's menu, when YouTube Music offers it.
  const coreSongMenu = songMenu;
  songMenu = function (song, ...rest) {
    coreSongMenu(song, ...rest);
    const first = $("menu-items").firstElementChild;
    pinButton("song", song.id, (label, run) => {
      if ($("menu-items").firstElementChild !== first) return;
      const button = node("button", "choice");
      button.append(icon(MENU_ICONS[label]), node("span", "", label));
      button.type = "button";
      button.addEventListener("click", () => {
        $("menu").close();
        run();
      });
      $("menu-items").insertBefore(button, $("menu-items").querySelector("[data-go]"));
      place(); // it grew: keep it inside the window
    }).catch(() => {});
  };

  // Settings.
  const inputs = $("v-settings").querySelectorAll("[data-lib]");

  function draw() {
    for (const input of inputs) {
      const value = lib[input.dataset.lib];
      if (input.type === "checkbox") input.checked = Boolean(value);
      else input.value = value || input.options[0].value;
      if (input.dataset.lib === "restricted") input.disabled = !lib.hide_explicit;
      if (input.dataset.lib === "per_artist") input.disabled = !lib.per_list;
      if (input.dataset.lib === "opus_only") input.disabled = lib.format !== "opus";
    }
    tabs.querySelector('[data-lib="podcasts"]').hidden = !lib.podcasts;
    if (!lib.podcasts && libTab === "podcasts") {
      libTab = "playlists";
      tab_();
    }
  }

  async function change(body) {
    try {
      say("");
      lib = await api("libsettings", body);
    } catch (error) {
      say(error.message, 8000);
    }
    draw();
  }

  for (const input of inputs) {
    input.addEventListener("change", async () => {
      const key = input.dataset.lib;
      await change({ [key]: input.type === "checkbox" ? input.checked : input.value });
      if (key === "hide_explicit" || key === "restricted" || key === "podcasts") {
        $("home").replaceChildren();
        $("explore").replaceChildren();
      }
    });
  }

  const load = () => api("libsettings").then((data) => {
    lib = data;
    draw();
  }).catch((error) => say(error.message, 8000));
  for (const button of document.querySelectorAll('[data-view="settings"]')) button.addEventListener("click", load);
  tabs.firstElementChild.setAttribute("aria-pressed", "true");
  load();
})();
