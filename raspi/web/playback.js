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
  const choice = (title, options, hint) => {
    const label = node("label", "field", hint ? "" : title);
    if (hint) {
      const words = node("span", "", title);
      words.append(node("small", "", hint));
      label.append(words);
    }
    const select = document.createElement("select");
    select.append(...options.map(([value, text]) => new Option(text, value)));
    label.append(select);
    return [label, select];
  };

  const [styleField, style] = choice("Crossfade style", [], "Blend at a steady rate, ease into and out of the fade, or switch the bass near the middle.");
  style.dataset.playback = "crossfade_style";
  const length = node("label", "field slide");
  const out = node("output", "", "");
  const range = document.createElement("input");
  range.type = "range";
  range.min = 1;
  range.max = 12;
  range.step = 1;
  range.dataset.playback = "crossfade_secs";
  range.addEventListener("input", () => { out.textContent = range.value + " s"; });
  const end = (text) => {
    const words = node("i", "", text);
    words.ariaHidden = "true";
    return words;
  };
  length.append(node("span", "", "Crossfade length"), end("1 s"), range, end("12 s"), out);
  const [stepField, steps] = choice("Volume step", [], "How far a notch of the mouse wheel, or the arrow keys, moves the volume.");
  steps.dataset.playback = "volume_step";
  const [sleepField, sleep] = choice("Sleep timer", [
    ["", "Off"], ["15", "15 minutes"], ["30", "30 minutes"], ["45", "45 minutes"], ["60", "1 hour"], ["120", "2 hours"], ["end", "End of song"],
  ]);
  const left = node("p", "hint", "");

  const [everyField, every] = choice("Mix one in after", Array.from({ length: 10 }, (_, i) => [i + 1, i ? i + 1 + " songs" : "Every song"]));
  every.dataset.playback = "smart_shuffle_every";
  const [modeField, mode] = choice("Shuffle", [["balanced", "Balanced"], ["random", "True random"]], "Balanced keeps songs by one artist apart. True random doesn't look at who plays.");
  mode.dataset.playback = "shuffle_mode";

  const sleeping = node("div", "");
  sleeping.append(sleepField, left);
  // Among the player's own switches, in the app's order (src/ui/pages.rs, settings_playback and settings_sound).
  const beside = (key) => view.querySelector('[data-setting="' + key + '"]').closest("label");
  beside("autoplay").after(
    toggle("pick_up_queue", "Pick up the queue from other devices", "When nothing is playing here, bring in the queue you last played on your phone or elsewhere, paused. Needs Premium."),
    toggle("resume_on_start", "Resume playback when the player starts", "Play the last song on from where you left it."),
    toggle("shuffle_unplayed_albums", "Shuffle only unplayed album tracks", "When you shuffle during an album, only tracks that haven't started playing in this queue are shuffled next."),
    toggle("smart_shuffle", "Smart shuffle", "While shuffling, songs like the one playing are mixed in."),
    everyField,
    modeField,
    sleeping,
  );
  const gapless = toggle("gapless", "Gapless playback", "Play consecutive songs without a pause between them, for albums and live sets that run together.");
  // They have something to do only while songs fade into each other, and gapless only while they don't.
  const fades = [length, styleField, toggle("crossfade_skips", "Crossfade when skipping", "Also fade into the next song when you skip ahead. Going back or picking a song still switches right away.")];
  beside("skip_silence").before(gapless, toggle("crossfade", "Crossfade songs", "Blend the end of each song into the start of the next."), ...fades);
  $("p-videos").append(toggle("play_songs", "Play songs, not music videos", "An official music video plays as its song, the album recording, when YouTube Music has one: no intros, skits or video-only edits. Lists still show what they hold."));
  beside("normalize").after(toggle("log_volume", "Logarithmic volume", "Space the volume slider out the way ears hear loudness, so quiet levels aren't squeezed into its first few pixels."), stepField);
  beside("pause_fade").after(toggle("high_quality", "High quality audio", "256 kbps instead of 128 kbps, for accounts with YouTube Premium. Applies from the next song. Slow to prepare on a Pi 2."));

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
    everyField.hidden = !saved.smart_shuffle;
    for (const row of fades) row.hidden = !saved.crossfade;
    const off = gapless.querySelector("input");
    off.disabled = saved.crossfade;
    off.checked = saved.gapless && !saved.crossfade;
    fillRanges();
  };
  api("playback").then(fill).catch((error) => say(error.message, 8000));

  view.addEventListener("change", async (event) => {
    const input = event.target;
    const key = input.dataset.playback;
    if (!key) return;
    let value = input.type === "checkbox" ? input.checked : input.value;
    if (key === "crossfade_secs" || key === "volume_step" || key === "smart_shuffle_every") value = Number(value);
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
      slider.dispatchEvent(new Event("input"));
    };
    slider.addEventListener("wheel", (event) => {
      if (event.deltaY) move(event, event.deltaY < 0);
    }, { passive: false });
    slider.addEventListener("keydown", (event) => {
      const up = event.key === "ArrowUp" || event.key === "ArrowRight";
      if (up || event.key === "ArrowDown" || event.key === "ArrowLeft") move(event, up);
    });
  }

  // A phone's buttons do too; held down, on and on.
  for (const [id, way] of [["volume-down", -1], ["volume-up", 1]]) {
    let held;
    const move = () => {
      const slider = $("volume");
      slider.value = Math.min(1, Math.max(0, Number(slider.value) + (way * step) / 100));
      slider.dispatchEvent(new Event("input"));
    };
    const stop = () => clearInterval(held);
    $(id).addEventListener("click", move);
    $(id).addEventListener("pointerdown", () => {
      stop();
      const since = Date.now();
      held = setInterval(() => Date.now() - since > 400 && move(), 150);
    });
    for (const end of ["pointerup", "pointercancel", "pointerleave", "contextmenu"]) $(id).addEventListener(end, stop);
    $(id).addEventListener("contextmenu", (event) => event.preventDefault());
  }

  document.addEventListener("visibilitychange", () => {
    if (!document.hidden) send("playback/pickup", {});
  });
}
