const form = document.querySelector("form");
const address = document.querySelector("#address");
const status = document.querySelector("#status");

chrome.storage.local.get("address").then((saved) => {
  if (saved.address) address.value = saved.address;
});

async function send(youtube) {
  const url = new URL(address.value);
  // Asked first, while the click still counts. A match pattern takes no port.
  if (!(await chrome.permissions.request({ origins: [`${url.protocol}//${url.hostname}/*`] }))) {
    return "Allow access to the dashboard, then try again.";
  }
  await chrome.storage.local.set({ address: url.origin });
  const cookies = await chrome.cookies.getAll({ url: youtube ? "https://music.youtube.com/" : "https://open.spotify.com/" });
  const signedIn = cookies.find((c) => (youtube ? c.name.endsWith("APISID") : c.name === "sp_dc"));
  if (!signedIn) {
    await chrome.tabs.create({ url: youtube ? "https://music.youtube.com/" : "https://accounts.spotify.com/login?continue=https%3A%2F%2Fopen.spotify.com%2F" });
    return "Sign in on the tab that opened, then click the button again.";
  }
  const response = await fetch(`${url.origin}/api/${youtube ? "signin" : "spotify/cookie"}`, {
    method: "POST",
    credentials: "include",
    headers: { "Content-Type": "application/json", "X-Requested-With": "aeri" },
    body: JSON.stringify(youtube ? { cookie: cookies.map((c) => `${c.name}=${c.value}`).join("; ") } : { sp_dc: signedIn.value }),
  });
  if (response.status === 401) {
    await chrome.tabs.create({ url: `${url.origin}/login` });
    return "Sign in to the dashboard, then click Send to Pi again.";
  }
  if (response.ok) return "Done. The Pi is signed in.";
  const body = await response.json().catch(() => ({}));
  return body.error || `The dashboard answered ${response.status}.`;
}

async function run(youtube) {
  status.textContent = "Sending…";
  status.textContent = await send(youtube).catch((e) => `Couldn't reach the dashboard (${e.message}).`);
}

form.addEventListener("submit", (event) => {
  event.preventDefault();
  run(true);
});
document.querySelector("#spotify").addEventListener("click", () => run(false));
