// Library features. Loaded after app.js, whose functions and globals it shares.
(() => {
  let lib = {};
  let tabLoads = 0;

  const el = (html) => {
    const box = document.createElement("div");
    box.innerHTML = html;
    return box.firstElementChild;
  };

  // Library tabs, swapped in place. Those of songs: where they come from, and the name of their own order.
  const songTabs = {
    songs: ["playlist?id=FEmusic_liked_videos", "Recently added"],
    liked: ["playlist?id=LM", "Recently liked"],
    history: ["history", "Recently played"],
    uploads: ["shelf?tab=uploads", "Recently added"],
    downloads: ["downloads", "Newest first"],
    cached: ["cached", "Recently played"],
  };
  const tabs = el('<div class="chips" role="group" aria-label="Library"></div>');
  const shelfList = el('<ul class="songs" hidden></ul>');
  for (const [name, label] of [["playlists", "Playlists"], ["songs", "Songs"], ["liked", "Liked songs"], ["albums", "Albums"], ["artists", "Artists"], ["podcasts", "Podcasts"], ["history", "History"], ["uploads", "Uploads"], ["downloads", "Downloads"], ["cached", "Cached"]]) {
    const chip = action(label, () => {
      libTab = name;
      // No place of its own to go Back to, as in the app.
      history.replaceState({ ...history.state, lib: name }, "");
      library();
    });
    chip.querySelector("svg")?.remove();
    chip.dataset.lib = name;
    tabs.append(chip);
  }
  const head = el('<div class="actions lib-head"></div>');
  const uploads = node("button", "chip primary", "Upload music");
  uploads.type = "button";
  uploads.prepend(icon(MENU_ICONS["Upload music"]));
  const pickUploads = el('<input type="file" accept=".mp3,.m4a,.flac,.ogg,.wma,audio/*" multiple hidden aria-label="Upload music">');
  uploads.addEventListener("click", () => pickUploads.click());
  pickUploads.addEventListener("change", () => {
    addLocal(pickUploads.files, true);
    pickUploads.value = "";
  });
  const uploadNote = node("p", "lib-note", "Or drop audio files anywhere on the window. MP3, M4A, FLAC, OGG and WMA.");
  const notes = {
    downloads: "Songs saved on this Pi. They play from their files, so they work offline and without signing in.",
    cached: "Songs kept on this Pi as they played. The oldest make room for new ones.",
  };
  const note = node("p", "lib-note", "");
  $("signin").before(tabs);
  $("playlists-box").append(shelfList);
  $("playlists").before(head, pickUploads, uploadNote, note);
  // Under the title with a phone's other round buttons, else at the head of the playlists.
  const make = $("new-playlist");
  const makeSeat = make.parentNode;
  make.prepend(icon(MENU_ICONS["New playlist"]));
  // Cards come most recent first; the other orders are by name.
  function sortCards(list) {
    const cards = [...list.children].filter((item) => item.querySelector(".card"));
    cards.forEach((item, i) => (item.at ??= i));
    const name = (item) => (item.words ??= fold(item.querySelector(".name").textContent));
    const sort = sorts()[libTab];
    const way = sort === "za" ? -1 : 1;
    cards.sort((a, b) => (sort && name(a) !== name(b) ? (name(a) < name(b) ? -way : way) : a.at - b.at));
    if (cards.some((item, i) => item !== list.children[i])) {
      list.classList.add("settled");
      list.append(...cards);
    }
  }
  const cardSort = (list) => {
    const box = node("div", "list-tools");
    box.append(sortButton(libTab, [["", "Recent"], ["title", "A–Z"], ["za", "Z–A"]], () => sortCards(list)));
    return box;
  };

  async function tab_() {
    const mine = ++tabLoads;
    const alive = () => mine === tabLoads && !$("v-library").hidden;
    const [path, own] = songTabs[libTab] || ["shelf?tab=" + libTab];
    say("");
    // Songs in rows; albums, artists and shows as cards.
    shelfList.className = own ? "songs" : "cards wrap";
    shelfList.replaceChildren(...skeletons());
    try {
      const data = await api(path);
      if (mine !== tabLoads) return;
      shelfList.className = own ? "songs" : "cards wrap";
      if (own && data.tracks.length) {
        const tools = (data.tools = songTools(shelfList, data, { key: "library-" + libTab, own, newest: true }));
        const buttons = playButtons(data.tracks, tools);
        // Play, Shuffle; History has only Shuffle.
        head.replaceChildren(...(libTab === "history" ? buttons.slice(1, 2) : libTab === "uploads" && state.uploads ? [uploads, buttons[1], tools.select] : [...buttons.slice(0, 2), tools.select]), tools.box);
        shelfList.replaceChildren(...songRows(data.tracks, undefined, tools.start));
        tools.draw();
        if (data.more) {
          data.first = data.tracks.length;
          rest(data, shelfList, alive);
        }
      } else {
        const cards = own ? [] : data.items.map(cardItem);
        shelfList.replaceChildren(...(cards.length ? cards : [node("li", "hint empty", libTab === "downloads" ? "No downloads yet. Download a song from its \u22ee menu, or a whole album or playlist from its page." : libTab === "cached" ? "Nothing kept yet. Turn on Keep played songs on disk in Settings, Advanced; songs you play then show here." : libTab === "uploads" ? "No uploads yet" : "Nothing here yet.")]));
        if (cards.length) {
          head.replaceChildren(cardSort(shelfList));
          sortCards(shelfList);
        }
      }
    } catch (error) {
      if (mine !== tabLoads) return;
      const item = node("li", "");
      item.append(failed(error, library));
      shelfList.replaceChildren(item);
    }
  }

  const coreLibrary = library;
  library = async function () {
    tabLoads++;
    stopPicking();
    for (const chip of tabs.children) chip.setAttribute("aria-pressed", String(chip.dataset.lib === libTab));
    const playlists = libTab === "playlists";
    // Downloads and kept songs are on the Pi; the rest is the account's.
    asks();
    if (!signedIn && !notes[libTab]) return face("signin");
    face("playlists-box");
    $("playlists").hidden = !playlists;
    shelfList.hidden = playlists;
    note.hidden = !notes[libTab];
    note.textContent = notes[libTab] || "";
    const mayUpload = libTab === "uploads" && state?.uploads;
    uploadNote.hidden = !mayUpload || phone.matches;
    shelfList.replaceChildren();
    head.replaceChildren(...(mayUpload ? [uploads] : []));
    placeMake();
    if (!playlists) return tab_();
    const mine = tabLoads;
    await coreLibrary();
    if (mine !== tabLoads) return;
    head.append(cardSort($("playlists")));
    sortCards($("playlists"));
  };
  function placeMake() {
    make.hidden = libTab !== "playlists";
    if (phone.matches) makeSeat.append(make);
    else if (libTab === "playlists") head.prepend(make);
  }
  phone.addEventListener("change", () => $("v-library").hidden || library());

  // A page's extra buttons, and a playlist's suggested songs.
  async function pinButton(kind, id, add) {
    const { pinned } = await api("speeddial?kind=" + kind + "&id=" + encodeURIComponent(id));
    if (pinned === null) return;
    add(pinned ? "Unpin from Listen again" : "Pin to Listen again", async () => {
      say("Saving…");
      if (await send2("speeddial", { kind, id, pin: !pinned })) {
        say(pinned ? "Unpinned from Listen again" : "Pinned to Listen again");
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
      button.replaceWith(inMenu(keepButton(id)));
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
      if (await send("add_to_playlist", { playlist: id, id: song.id }) && load === loads) page();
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
    const { kind, id } = pages.at(-1) || {};
    const done = corePage();
    const load = loads;
    await done;
    if (load !== loads) return;
    const actions = $("page-actions");
    if (kind === "newreleases") {
      for (const list of $("page").querySelectorAll(".cards")) list.classList.add("wrap");
    }
    if (kind !== "playlist" && kind !== "album" && kind !== "artist") return;
    const own = id === "LM" || id === "FEmusic_liked_videos";
    try {
      if (kind === "playlist" && signedIn && id !== "FEmusic_liked_videos") actions.append(inMenu(keepButton(id)));
      if (!own) {
        await pinButton(kind, id, (label, run) => {
          if (load === loads) actions.append(inMenu(action(label, async () => { if ((await run()) && load === loads) page(); })));
        });
      }
      if (load === loads) tuck();
      if (kind === "playlist" && !own && load === loads) {
        const box = node("div", "shelf");
        $("page").append(box);
        await suggestions(id, load, box);
      }
    } catch (error) {
      if (load === loads) say(error.message, 8000);
    }
  };

  // Pin to Listen again in a song's menu, when YouTube Music offers it.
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
      $("menu-items").insertBefore(button, $("menu-items").querySelector(":scope > [data-copy], :scope > [data-part='Go to']"));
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
      if (input.dataset.lib .startsWith("opus_")) input.disabled = lib.format !== "opus";
    }
    tabs.querySelector('[data-lib="podcasts"]').hidden = !lib.podcasts;
    if (!lib.podcasts && libTab === "podcasts") {
      libTab = "playlists";
      if (!$("v-library").hidden) library();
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
