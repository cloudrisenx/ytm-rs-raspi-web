// Playback features. Loaded after app.js, whose functions and globals it shares.
"use strict";

{
  const view = $("v-settings");
  let step = 5;
  let pickups = null;

  const toggle = (key, title, hint) => {
    const label = node("label", "switch");
    const words = node("span", "", title);
    words.append(node("small", "", hint));
    const input = document.createElement("input");
    input.type = "checkbox";
    input.dataset.playback = key;
    label.append(words, input);
    return label;
  };
  const choice = (title, options) => {
    const label = node("label", "field", title);
    const select = document.createElement("select");
    select.append(...options.map(([value, text]) => new Option(text, value)));
    label.append(select);
    return [label, select];
  };

  const [styleField, style] = choice("Crossfade style", []);
  style.dataset.playback = "crossfade_style";
  const length = node("label", "field");
  const out = node("output", "", "");
  const words = node("span", "", "Crossfade length ");
  words.append(out);
  const range = document.createElement("input");
  range.type = "range";
  range.min = 1;
  range.max = 12;
  range.step = 1;
  range.dataset.playback = "crossfade_secs";
  range.addEventListener("input", () => { out.textContent = range.value + " s"; });
  length.append(words, range);
  const [stepField, steps] = choice("Volume step", []);
  steps.dataset.playback = "volume_step";
  const [sleepField, sleep] = choice("Sleep timer", [
    ["", "Off"], ["15", "15 minutes"], ["30", "30 minutes"], ["45", "45 minutes"], ["60", "1 hour"], ["120", "2 hours"], ["end", "End of song"],
  ]);
  const left = node("p", "hint", "");

  const sleeping = node("div", "");
  sleeping.append(sleepField, left);
  $("p-playback").append(
    sleeping,
    toggle("gapless", "Gapless playback", "No pause between songs; off while crossfade is on"),
    toggle("crossfade", "Crossfade", "Fade each song into the next"),
    length, styleField,
    toggle("crossfade_skips", "Crossfade on skip", "Next fades too"),
    toggle("resume_on_start", "Resume playback on start", "Play on where it stopped"),
    toggle("pick_up_queue", "Queue from other devices", "When idle, pick up what you played elsewhere"),
    toggle("smart_shuffle", "Smart shuffle", "Shuffle mixes in similar songs"),
    toggle("shuffle_unplayed_albums", "Shuffle only unplayed album tracks", "Heard songs stay behind"),
  );
  $("p-videos").append(toggle("play_songs", "Songs, not music videos", "Play the song version of a music video"));
  $("p-sound").append(
    toggle("high_quality", "High quality audio", "Needs Premium; preparing it is slow on a Pi 2"),
    toggle("log_volume", "Logarithmic volume", "The slider follows loudness"),
    stepField,
  );

  const fill = (saved) => {
    if (!style.options.length) {
      style.append(...saved.styles.map((s) => new Option(s.name, s.key)));
      steps.append(...saved.steps.map((s) => new Option(s + "%", s)));
    }
    for (const input of view.querySelectorAll("[data-playback]")) {
      const value = saved[input.dataset.playback];
      if (input.type === "checkbox") input.checked = value;
      else input.value = value;
    }
    out.textContent = saved.crossfade_secs + " s";
  };
  api("playback").then(fill).catch((error) => say(error.message, 8000));

  view.addEventListener("change", async (event) => {
    const input = event.target;
    const key = input.dataset.playback;
    if (!key) return;
    let value = input.type === "checkbox" ? input.checked : input.value;
    if (key === "crossfade_secs" || key === "volume_step") value = Number(value);
    try {
      fill(await api("playback", { [key]: value }));
    } catch (error) {
      say(error.message, 8000);
    }
  });
  sleep.addEventListener("change", () => {
    send("playback/sleep", sleep.value === "end" ? { end: true } : { minutes: Number(sleep.value) });
    sleep.blur();
  });

  const showBefore = show;
  show = (next) => {
    showBefore(next);
    step = next.volume_step || step;
    const timer = next.sleep;
    if (!timer) {
      left.textContent = "";
      if (document.activeElement !== sleep) sleep.value = "";
    } else if (timer.end) {
      left.textContent = "Pauses at the end of this song.";
      sleep.value = "end";
    } else {
      left.textContent = "Pauses in " + clock(timer.seconds) + ".";
    }
    if (next.picked_up) {
      if (pickups !== null && next.picked_up.count > pickups) say("From another device: " + next.picked_up.title);
      pickups = next.picked_up.count;
    }
  };

  // The wheel and arrow keys move the volume by the chosen step.
  for (const id of ["volume", "bar-volume"]) {
    const slider = $(id);
    const move = (event, up) => {
      event.preventDefault();
      slider.value = Math.min(1, Math.max(0, Number(slider.value) + (up ? step : -step) / 100));
      slider.dispatchEvent(new Event("change"));
    };
    slider.addEventListener("wheel", (event) => {
      if (event.deltaY) move(event, event.deltaY < 0);
    }, { passive: false });
    slider.addEventListener("keydown", (event) => {
      const up = event.key === "ArrowUp" || event.key === "ArrowRight";
      if (up || event.key === "ArrowDown" || event.key === "ArrowLeft") move(event, up);
    });
  }

  document.addEventListener("visibilitychange", () => {
    if (!document.hidden) send("playback/pickup", {});
  });
}
