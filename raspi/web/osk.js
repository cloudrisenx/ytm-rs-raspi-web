// On-screen keyboard for the screen plugged into the Pi, when no real keyboard is.
(() => {
  if (!["localhost", "127.0.0.1"].includes(location.hostname)) return;
  document.documentElement.classList.add("kiosk"); // a Pi is drawing this page itself
  const SKIP = ["checkbox", "radio", "range", "file", "button", "submit", "color", "hidden"];
  const PAGES = [["1234567890", "qwertyuiop", "asdfghjkl", "zxcvbnm"], ["!@#$%^&*()", "-_=+[]{}\\|", ";:'\"`~/?", "<>,."]];
  const box = document.createElement("div");
  box.id = "osk";
  box.hidden = true;
  let field = null, page = 0, shift = false;

  const type = (text, back) => {
    let start = field.selectionStart, end = field.selectionEnd;
    if (start === null) { // number and email fields have no caret to read
      field.value = back ? field.value.slice(0, -1) : field.value + text;
    } else {
      if (back && start === end) start = Math.max(0, start - 1);
      field.setRangeText(text, start, end, "end");
    }
    field.dispatchEvent(new Event("input", { bubbles: true }));
  };

  const enter = () => {
    const form = field.form;
    if (form) form.requestSubmit();
    else field.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true }));
  };

  const draw = () => {
    const key = (label, run, wide) => {
      const b = document.createElement("button");
      b.type = "button";
      b.textContent = label;
      if (wide) b.className = wide;
      b.onclick = run;
      return b;
    };
    const rows = PAGES[page].map((keys) => [...keys].map((c) => {
      const ch = shift ? c.toUpperCase() : c;
      return key(ch, () => { type(ch); if (shift) { shift = false; draw(); } });
    }));
    rows[3].unshift(key("Shift", () => { shift = !shift; draw(); }, "wide"));
    rows[3].push(key("Delete", () => type("", true), "wide"));
    rows.push([
      key(page ? "abc" : "?123", () => { page = 1 - page; draw(); }, "wide"),
      key("Space", () => type(" "), "space"),
      key("Enter", enter, "wide"),
      key("Close", () => { box.hidden = true; }, "wide"),
    ]);
    box.replaceChildren(...rows.map((keys) => {
      const row = document.createElement("div");
      row.append(...keys);
      return row;
    }));
  };
  box.addEventListener("pointerdown", (event) => event.preventDefault()); // the field keeps the focus

  const show = async (target) => {
    if (!target?.matches?.("input, textarea") || SKIP.includes(target.type) || target.readOnly) return;
    field = target;
    // Asked every time: a keyboard can be plugged in or out.
    const real = await fetch("/api/keyboard").then((r) => r.json()).then((d) => d.physical).catch(() => false);
    if (real || document.activeElement !== field) return;
    draw();
    (field.closest("dialog") || document.body).append(box); // a modal dialog blocks what's outside it
    box.hidden = false;
    field.scrollIntoView({ block: "center" });
  };
  addEventListener("focusin", (event) => show(event.target));
  addEventListener("pointerup", (event) => show(event.target)); // tapped again after Close
  addEventListener("focusout", () => setTimeout(() => { if (document.activeElement !== field) box.hidden = true; }, 100));
  show(document.activeElement); // the password field has the focus already
})();
