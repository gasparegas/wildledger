"use strict";
const RARITY = ["basic", "common", "uncommon", "rare", "mythic"];
const COLORS = ["W", "U", "B", "R", "G"];
const TYPES = ["creature", "instant", "sorcery", "enchantment", "artifact", "planeswalker", "battle", "land"];
const LANGS = { en: "English", it: "Italiano", fr: "Français", de: "Deutsch", es: "Español", pt: "Português", ja: "日本語", ko: "한국어" };
const PAGE_SIZE = 40;
// Arena set codes that Scryfall spells differently.
const SCRYFALL_SETS = { DAR: "dom", CONF: "con" };
const PAGES = ["collection", "decks", "plan", "sets", "export", "guide"];

// Inside the desktop app the engine is called directly; in a browser, over HTTP.
const desktop = window.__TAURI__?.core;
const KEPT = ["lists", "plan", "seen", "remember", "toured"];
// Saved lists and choices: the app also keeps them in a file next to the collection.
function keep(name, value) {
  localStorage.setItem(name, value);
  desktop?.invoke("store_set", { name, value }).catch(() => toast(t("errFailed")));
}
async function recall() {
  for (const name of desktop ? KEPT : []) {
    const value = await desktop.invoke("store_get", { name }).catch(() => null);
    const kept = localStorage.getItem(name);
    if (value !== null) localStorage.setItem(name, value);
    // No readable file: keep this copy and write it again.
    else if (kept !== null) keep(name, kept);
  }
}

const browserLang = navigator.language.slice(0, 2);
let lang = localStorage.getItem("lang") || (LANGS[browserLang] ? browserLang : "en");
let summary = null;
let terms = null;
let setNames = {};
const cache = {};

const t = (key, values = {}) => Object.entries(values).reduce(
  (text, [k, v]) => text.replace(`{${k}}`, v), (TEXT[lang] || TEXT.en)[key] ?? key);

// Text is only ever added as text nodes: deck names and files are never parsed as HTML.
function el(tag, attributes = {}, ...children) {
  const node = document.createElement(tag);
  for (const [name, value] of Object.entries(attributes)) {
    if (name.startsWith("on")) node.addEventListener(name.slice(2), value);
    else if (value !== false && value != null) node.setAttribute(name, value === true ? "" : value);
  }
  node.append(...children.flat().filter(c => c != null && c !== false && c !== ""));
  return node;
}
const hidden = text => el("span", { class: "sr" }, text);

async function api(path, options) {
  if (desktop) {
    const body = options?.body ? JSON.parse(options.body) : null;
    return desktop.invoke("api", { path, lang, body }).catch(code => { throw new Error(code); });
  }
  const response = await fetch(`${path}?lang=${lang}`, options);
  const body = await response.json();
  if (!response.ok) throw new Error(body.error);
  return body;
}
// A failed answer is not kept: the next visit asks again.
const load = name => {
  const key = `${name}:${lang}`;
  return cache[key] ??= api(`/api/${name}`).catch(error => { delete cache[key]; throw error; });
};

const setName = code => setNames[(SCRYFALL_SETS[code] || code).toLowerCase()] || code;
let namesAsked;
async function loadSetNames() {
  try {
    const body = await (await fetch("https://api.scryfall.com/sets")).json();
    setNames = Object.fromEntries(body.data.map(s => [s.code, s.name]));
  } catch { /* offline: set codes are shown instead */ }
}

/* ---- short messages ---- */
const toasts = document.getElementById("toasts");
function toast(message, action, run) {
  const node = el("div", { class: "toast" }, el("span", {}, message));
  const close = () => node.remove();
  if (action) node.append(el("button", { onclick: () => { close(); run(); } }, action));
  // An open dialog covers the page, so the message has to live inside it.
  const host = dialog.open ? dialog : document.body;
  if (toasts.parentElement !== host) host.append(toasts);
  toasts.append(node);
  while (toasts.childElementCount > 3) toasts.firstElementChild.remove();
  // Anything you can act on stays long enough to be reached.
  setTimeout(close, action ? 12000 : 3500);
}

/* ---- card images ---- */
// Scryfall asks clients to stay under 10 requests a second.
const queue = [];
setInterval(() => { const job = queue.shift(); if (job) job(); }, 120);
const watcher = new IntersectionObserver(entries => {
  for (const entry of entries) {
    if (!entry.isIntersecting) continue;
    watcher.unobserve(entry.target);
    queue.push(() => showImage(entry.target));
  }
}, { rootMargin: "300px" });

function imageSources(card) {
  const set = SCRYFALL_SETS[card.set] || card.set.toLowerCase();
  const image = "?format=image&version=normal";
  const bySet = `https://api.scryfall.com/cards/${set}/${encodeURIComponent(card.number)}`;
  return [lang !== "en" && `${bySet}/${lang}${image}`,
          `https://api.scryfall.com/cards/arena/${card.id}${image}`,
          `${bySet}${image}`].filter(Boolean);
}

function showImage(box) {
  const sources = JSON.parse(box.dataset.sources);
  const image = el("img", { alt: "" });
  image.addEventListener("load", () => box.classList.add("loaded"));
  image.addEventListener("error", () => {
    sources.shift();
    if (sources.length) queue.push(() => { image.src = sources[0]; });
    else { image.remove(); box.classList.add("failed"); }
  });
  image.src = sources[0];
  box.append(image);
}

function art(card) {
  const box = el("span", { class: "art", "data-sources": JSON.stringify(imageSources(card)) },
                 el("span", {}, card.name));
  watcher.observe(box);
  return box;
}

/* ---- small pieces ---- */
// Letters as well as colour, so nothing depends on seeing the difference.
const pip = symbol => el("span", { class: `pip ${COLORS.includes(symbol) ? symbol : "N"}`,
                                   title: terms.colors[symbol] || symbol }, symbol);
const manaCost = cost => el("span", { class: "mana", role: "img", "aria-label": cost.replace(/[{}]/g, " ") },
  (cost.match(/\{[^}]+\}/g) || []).map(s => pip(s.slice(1, -1))));
const colorPips = colors => el("span", {}, colors.map(pip), hidden(colors.map(c => terms.colors[c]).join(", ")));
const gem = (rarity, n) => el("span", { class: `gem ${rarity}`, title: t(rarity) }, String(n), hidden(` ${t(rarity)}`));
const costs = wildcards => el("span", { class: "cost" },
  RARITY.slice(1).filter(r => wildcards[r]).map(r => gem(r, wildcards[r])));

function ownership(owned, unlimited) {
  if (unlimited) return el("span", { class: "marks" },
    el("span", { class: "tally", "aria-hidden": "true" }, "∞"), hidden(t("gCopiesT") + ": ∞"));
  return el("span", { class: "marks" },
    el("span", { "aria-hidden": "true" }, owned > 4 ? "" : [0, 1, 2, 3].map(i => el("i", { class: i < owned ? "on" : "" }))),
    el("span", { class: "tally" }, owned > 4 ? `×${owned}` : `${owned}/4`), hidden(t("ownedOf", { n: owned })));
}

function cardTile(card, inDeck, around = () => [card.id]) {
  const owned = card.owned;
  return el("button", { class: `tile ${card.rarity}`, onclick: () => openCard(card.id, around()) },
    art(card), hidden(card.name),
    inDeck ? el("span", { class: "indeck" }, t("inDeck", { n: inDeck })) : "",
    !inDeck && card.new ? el("span", { class: "new" }, t("newCopies", { n: card.new })) : "",
    ownership(owned, card.rarity === "basic"));
}

function select(label, options, value, onchange) {
  const node = el("select", { "aria-label": label, onchange: e => onchange(e.target.value) },
    options.map(([v, text]) => el("option", { value: v }, text)));
  node.value = value;
  return node;
}

// Some browsers refuse the clipboard API: fall back to copying a selection.
async function copy(text) {
  try {
    await navigator.clipboard.writeText(text);
    return true;
  } catch {
    const box = el("textarea", { class: "sr", readonly: true });
    box.value = text;
    const focused = document.activeElement;
    (dialog.open ? dialog : document.body).append(box);
    box.select();
    const done = document.execCommand("copy");
    box.remove();
    focused?.focus();
    return done;
  }
}

function copyButton(label, text) {
  return el("button", { onclick: async () => toast(t(await copy(text) ? "copied" : "copyFailed")) }, label);
}

// Wide tables scroll inside their own box instead of stretching the page.
const table = (...content) => el("div", { class: "scroll", tabindex: "0" }, el("table", {}, ...content));
const heading = (label, numeric) => el("th", { scope: "col", class: numeric ? "num" : "" }, label);

// Pressing it asks the system for your password, then saves what was found.
let updating = false;
function updateButton() {
  const button = el("button", { class: "button", onclick: update }, t(updating ? "updating" : "update"));
  button.disabled = updating;
  return button;
}
async function update() {
  if (updating) return;
  updating = true;
  scan = { since: Date.now(), percent: null };
  outcome = "";
  updated = false;
  const timer = setInterval(async () => {
    scan.percent = await desktop.invoke("scan_progress").catch(() => null) ?? scan.percent;
    const shown = document.getElementById("scan");
    if (shown) shown.replaceWith(scanBar());
  }, 1000);
  render();
  try {
    const found = await desktop.invoke("update_collection", { lang, remember: remember() });
    summary = null;
    for (const key of Object.keys(cache)) delete cache[key];
    updated = true;
    outcome = t("updateDone", { n: found.cards, c: found.copies });
    // Say what this update found; a first reading has nothing to compare with.
    if (found.new !== null) outcome += " " + (found.new ? t("updateNew", { n: found.new }) : t("updateSame"));
    toast(outcome);
  } catch (code) {
    const problem = { arena_not_running: "errRunning", no_access: "errAccess", not_found: "errFound", no_decks: "errDecks" };
    // Cancelling the password window is a choice, not an error.
    if (code !== "cancelled" && code !== "busy") {
      outcome = t(problem[code] || "errFailed");
      toast(outcome);
    }
  }
  clearInterval(timer);
  updating = false;
  render();
}

// The same news stays until something changes, so it says since when.
function newsText({ new: n, since }) {
  if (!since) return t("newSince", { n });
  const date = new Date(since * 1000).toLocaleString(lang, { day: "numeric", month: "long", hour: "2-digit", minute: "2-digit" });
  return t("newDated", { n, date });
}

// A scan takes minutes: show that it is moving, and how it ended.
let scan = { since: 0, percent: null }, outcome = "";
function scanBar() {
  if (!updating) return outcome ? el("p", { class: "news", role: "status" }, outcome) : "";
  const bar = el("progress", { max: "100", "aria-label": t("updating") });
  if (scan.percent !== null) bar.value = scan.percent;
  const seconds = Math.round((Date.now() - scan.since) / 1000);
  const time = `${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, "0")}`;
  return el("div", { id: "scan" }, bar,
    el("p", {}, scan.percent === null ? t("scanWaiting") : t("scanReading", { p: scan.percent }), " (", time, ")"),
    el("p", { class: "muted" }, t("scanNote")));
}

// The installed reader: asked for once, always by choice, always removable.
let reader = { supported: false, installed: false, present: false };
const remember = () => reader.supported && localStorage.getItem("remember") === "1";
// Only macOS asks for a password, and only there can the reader be installed.
const whyPassword = open => !reader.supported ? "" : el("details", { class: "why", open },
  el("summary", {}, t("whyTitle")), ["why1", "why2", "why3"].map(k => el("p", {}, t(k))));
function readerChoice() {
  if (!reader.supported) return "";
  if (reader.installed) return el("p", {}, t("installed"));
  const box = el("input", { type: "checkbox", onchange: e => keep("remember", e.target.checked ? "1" : "0") });
  box.checked = remember();
  return el("div", {}, el("label", {}, box, " ", t("remember")), el("p", { class: "muted" }, t("rememberNote")));
}
function removeButton() {
  if (!reader.present) return "";
  return el("p", {}, el("button", { onclick: async () => {
    try {
      await desktop.invoke("remove_reader", { lang });
      keep("remember", "0");
      toast(t("removed"));
    } catch (code) {
      if (code !== "cancelled") toast(t("errFailed"));
    }
    render();
  } }, t("removeReader")));
}

// The guide: three steps, each ticked by what the app can see for itself.
let arena = { database: true, running: false, decks: false }, watching = 0, updated = false;
const touring = () => Boolean(desktop) && localStorage.getItem("toured") !== "1";
const arenaStep = () => updated ? 4 : !arena.running || !arena.database ? 1 : !arena.decks ? 2 : 3;
const endTour = () => { keep("toured", "1"); location.hash = "collection"; render(true); };

// Simplified pictures of Arena: the pulsing part is where to click, in order.
function arenaPicture(step) {
  const spot = (order, ...content) => el("span", { class: `spot spot${order}` }, ...content);
  const bar = (...items) => el("div", { class: "mock-bar" }, ...items);
  const body = step === 1 ? [el("div", { class: "mock-mid" }, spot(1, "▶ MTG Arena"))]
    : step === 2 ? [bar(el("span", {}, "Home"), el("span", {}, t("decks")), spot(1, "⚙ ", t("aOptions"))),
      el("div", { class: "mock-mid" }, spot(2, t("aAccount")), spot(3, "☑ ", t("aLogs")))]
    : [bar(el("span", {}, "Home"), spot(1, t("decks"))),
      el("div", { class: "mock-mid" }, ...[0, 1, 2].map(() => el("span", { class: "mock-deck" })))];
  return el("div", { class: "mock", "aria-hidden": "true" }, el("div", { class: "mock-title" }, "● ● ●  MTG Arena"), ...body);
}

function stepBody(step) {
  if (step === 1) {
    if (!arena.database) return [el("p", { role: "alert" }, t("noDatabase"))];
    return [el("p", {}, t("tour1")), arenaPicture(1), el("button", { class: "button", onclick: async () => {
      await desktop.invoke("open_arena").catch(() => toast(t("openFailed")));
    } }, t("openArena"))];
  }
  if (step === 2) return [el("p", {}, t("tour2")), arenaPicture(2), el("p", { class: "muted", role: "status" }, t("tour2Wait"))];
  return [el("p", {}, t("tour3")), arenaPicture(3), updateButton(), scanBar(), readerChoice(), whyPassword(false)];
}

function tour() {
  const now = arenaStep();
  const steps = [1, 2, 3].map(n => el("li", { class: n < now ? "done" : n === now ? "now" : "next",
    "aria-current": n === now ? "step" : null },
    el("h3", {}, n < now ? "✓ " : `${n}. `, t(`tour${n}T`)), n === now ? stepBody(n) : ""));
  return [el("h2", { tabindex: "-1" }, t("tourTitle")), el("ol", { class: "tour" }, steps),
    now === 4 ? el("div", {}, el("p", { class: "news", role: "status" }, outcome),
      el("button", { class: "button", onclick: endTour }, t("tourGo")))
      : el("button", { onclick: endTour }, t("tourSkip"))];
}

// Look again every two seconds while the guide is on screen; redraw only on news.
async function showTour(page, turn) {
  clearTimeout(watching);
  arena = await desktop.invoke("arena_status").catch(() => arena);
  if (turn !== drawing) return;
  reader = await desktop.invoke("reader_status").catch(() => reader);
  if (turn !== drawing) return;
  page.replaceChildren(...tour());
  const look = async () => {
    if (turn !== drawing) return;
    const next = updating ? arena : await desktop.invoke("arena_status").catch(() => arena);
    if (turn !== drawing) return;
    if (JSON.stringify(next) !== JSON.stringify(arena)) {
      arena = next;
      page.replaceChildren(...tour());
    }
    watching = setTimeout(look, 2000);
  };
  watching = setTimeout(look, 2000);
}

function welcome() {
  return [el("h2", { tabindex: "-1" }, t("welcomeTitle")), el("p", { class: "news" }, t("welcomeNotice")),
    el("ol", {}, ["welcome1", "welcome2", "welcome3"].map(k => el("li", {}, t(k)))),
    whyPassword(true),
    el("button", { class: "button", onclick: () => { keep("seen", "1"); render(true); } }, t("welcomeOk"))];
}

function updateHelp(open) {
  if (desktop) return el("div", { class: "update" }, open ? el("p", {}, t("welcome2")) : "", updateButton(),
    scanBar(), readerChoice(), whyPassword(open), removeButton());
  return el("details", { class: "update", open },
    el("summary", {}, t("howUpdate")),
    el("p", {}, t(summary.updated ? "rescan" : "empty")),
    el("ol", {}, ["step1", "step2", "step3"].map(k => el("li", {}, t(k)))),
    el("p", { class: "muted" }, t("updateWhy")),
    el("details", {}, el("summary", {}, t("useTerminal")), el("p", {}, el("code", {}, summary.scan_command)),
      copyButton(t("copy"), summary.scan_command)));
}
function status() {
  if (!summary.updated) return updateHelp(true);
  const date = new Date(summary.updated * 1000).toLocaleString(lang, { dateStyle: "medium", timeStyle: "short" });
  return el("div", {}, el("p", { class: "muted" }, t("updated", { d: date })), updateHelp(false));
}

/* ---- card dialog ---- */
const dialog = document.getElementById("card");
dialog.addEventListener("click", e => { if (e.target === dialog) dialog.close(); });
dialog.addEventListener("close", () => document.body.append(toasts));

let browsing = { ids: [], at: 0 };
let stepped = 0;
function step(by) {
  stepped = by;
  const at = browsing.at + by;
  if (at >= 0 && at < browsing.ids.length) openCard(browsing.ids[at], browsing.ids);
}
// Listen on the page: focus can fall outside the dialog, for instance after copying.
addEventListener("keydown", e => {
  if (!dialog.open) return;
  if (e.key === "ArrowLeft") step(-1);
  if (e.key === "ArrowRight") step(1);
});

let opening = 0;
async function openCard(id, ids = [id]) {
  const turn = ++opening;
  browsing = { ids, at: Math.max(0, ids.indexOf(id)) };
  let card;
  try { card = await api(`/api/card/${id}`); } catch { return toast(t("failed")); }
  if (turn !== opening) return;  // a later key press already asked for another card
  const arrow = (by, symbol, label) => el("button", { type: "button", "data-by": String(by), "aria-label": label, title: label,
    disabled: !browsing.ids[browsing.at + by], onclick: () => step(by) }, symbol);
  const short = Math.max(0, 4 - card.owned);
  const picture = art(card);
  if (toasts.parentElement === dialog) document.body.append(toasts);
  dialog.replaceChildren(
    el("form", { method: "dialog", class: "close" },
      ids.length > 1 ? el("span", { class: "around" }, arrow(-1, "‹", t("prevCard")),
        el("span", { class: "muted" }, `${browsing.at + 1} / ${ids.length}`), arrow(1, "›", t("nextCard"))) : el("span"),
      el("button", {}, t("close"))),
    el("div", { class: "detail" }, picture,
      el("div", {},
        card.faces.map((face, i) => el("section", {},
          el(i ? "h3" : "h2", { id: i ? false : "card-name" }, face.name, " ", face.cost ? manaCost(face.cost) : ""),
          el("p", { class: "muted" }, face.type_line, face.power ? ` · ${face.power}/${face.toughness}` : ""),
          face.rules.map(line => el("p", { class: "rules" }, line)))),
        lang !== "en" && card.english !== card.name ? el("p", { class: "muted", lang: "en" }, card.english) : "",
        el("p", {}, el("span", { class: `gem ${card.rarity}` }, t(card.rarity)), " · ", t("youOwn", { n: card.owned })),
        card.formats.length ? el("p", {}, `${t("legalIn")}: ${card.formats.map(f => FORMATS[f]).join(", ")}`) : "",
        short && card.cheapest && card.cheapest !== "basic"
          ? el("p", {}, t("toPlayset", { n: short, r: t(card.cheapest) })) : "",
        el("p", {}, copyButton(t("copyName"), card.name)),
        el("h3", {}, t("printings")),
        table(el("thead", {}, el("tr", {}, heading(t("set")), heading(t("number"), true),
                                      heading(t("rarity")), heading(t("have"), true))),
          el("tbody", {}, card.printings.map(p => el("tr", {},
            el("td", {}, `${setName(p.set)} (${p.set})`), el("td", { class: "num" }, p.number),
            el("td", {}, t(p.rarity)), el("td", { class: "num" }, String(p.count)))))))));
  if (!dialog.open) dialog.showModal();
  // The arrows are rebuilt with the card: give the focus back to the one in use.
  if (stepped) dialog.querySelector(`[data-by="${stepped}"]:not(:disabled)`)?.focus();
  stepped = 0;
}

/* ---- collection ---- */
const emptyFilters = () => ({ text: "", colors: [], set: "", rarity: "", type: "", value: "", copies: "", format: "", sort: "name" });
let filters = emptyFilters();
let filtersOpen = false;
const FORMATS = { standard: "Standard", pioneer: "Pioneer", historic: "Historic", timeless: "Timeless" };

async function collectionPage() {
  const cards = await load("cards");
  let limit = PAGE_SIZE, drawn = 0, list = [];
  const count = el("p", { class: "muted", role: "status" });
  const filterTitle = el("summary", {}, t("filters"));
  const grid = el("div", { class: "grid" });
  const more = el("button", { class: "more", onclick: () => { limit += PAGE_SIZE; draw(); } }, t("more"));

  function refresh() {
    const matches = matcher(filters.text.trim(), terms.types);
    const wanted = filters.colors;
    list = cards.filter(c =>
      matches(c) &&
      (!wanted.length || wanted.some(w => w === "C" ? !c.colors.length : w === "M" ? c.colors.length > 1 : c.colors.includes(w))) &&
      (!filters.set || c.set === filters.set) && (!filters.format || c.formats.includes(filters.format)) && (!filters.rarity || c.rarity === filters.rarity) &&
      (!filters.type || c.types.includes(filters.type)) &&
      (filters.value === "" || (filters.value === "7" ? c.cmc >= 7 : c.cmc === Number(filters.value))) &&
      (!filters.copies || (filters.copies === "new" ? c.new > 0 : (filters.copies === "full") === (c.owned >= 4))));
    const byName = (a, b) => a.name.localeCompare(b.name, lang);
    list.sort({ name: byName, cost: (a, b) => a.cmc - b.cmc || byName(a, b),
                rarity: (a, b) => RARITY.indexOf(b.rarity) - RARITY.indexOf(a.rarity) || byName(a, b) }[filters.sort]);
    count.textContent = list.length
      ? t("shown", { n: list.length, c: list.reduce((sum, c) => sum + c.count, 0) }) : t("nothing");
    const active = [filters.colors.length, filters.set, filters.rarity, filters.type,
                    filters.value !== "", filters.copies, filters.format].filter(Boolean).length;
    if (filterTitle) filterTitle.textContent = active ? `${t("filters")} (${active})` : t("filters");
    limit = PAGE_SIZE; drawn = 0; grid.replaceChildren(); draw();
  }
  function draw() {
    grid.append(...list.slice(drawn, limit).map(c => cardTile(c, 0, () => list.map(x => x.id))));
    drawn = Math.min(limit, list.length);
    more.hidden = drawn >= list.length;
  }
  const set = key => value => { filters[key] = value; refresh(); };
  const colorToggle = (code, label) => el("button", { class: "toggle", "aria-pressed": String(filters.colors.includes(code)), title: label,
    onclick: e => {
      const on = !filters.colors.includes(code);
      filters.colors = on ? [...filters.colors, code] : filters.colors.filter(c => c !== code);
      e.currentTarget.setAttribute("aria-pressed", String(on));
      refresh();
    } }, code === "M" ? "★" : pip(code), hidden(label));
  const sets = [...new Set(cards.map(c => c.set))].sort((a, b) => setName(a).localeCompare(setName(b)));
  const bar = el("div", { class: "bar" },
    el("input", { type: "search", placeholder: t("search"), "aria-label": t("search"), value: filters.text,
                  oninput: e => set("text")(e.target.value) }),
    el("span", { class: "toggles", role: "group", "aria-label": t("colors") },
       COLORS.map(c => colorToggle(c, terms.colors[c])), colorToggle("C", terms.colors.C), colorToggle("M", t("multicolor"))));
  const folded = el("details", { class: "filters", open: filtersOpen },
    filterTitle,
    el("div", { class: "bar" },
      select(t("allTypes"), [["", t("allTypes")], ...TYPES.map(k => [k, terms.types[k]])], filters.type, set("type")),
      select(t("manaValue"), [["", t("allCosts")], ...[0, 1, 2, 3, 4, 5, 6, 7].map(n => [String(n), `${t("manaValue")} ${n === 7 ? "7+" : n}`])], filters.value, set("value")),
      select(t("rarity"), [["", t("allRarities")], ...RARITY.slice(1).map(r => [r, t(r)])], filters.rarity, set("rarity")),
      select(t("gFormatsT"), [["", t("allFormats")], ...Object.entries(FORMATS)], filters.format, set("format")),
      select(t("set"), [["", t("allSets")], ...sets.map(s => [s, `${setName(s)} (${s})`])], filters.set, set("set")),
      select(t("have"), [["", t("allCopies")], ["full", t("playset")], ["less", t("incomplete")],
        ...(summary.new ? [["new", t("onlyNew")]] : [])], filters.copies, set("copies")),
      select(t("byName"), [["name", t("byName")], ["cost", t("byCost")], ["rarity", t("byRarity")]], filters.sort, set("sort")),
      el("button", { onclick: () => { filters = emptyFilters(); render(); } }, t("reset"))));
  folded.addEventListener("toggle", () => { filtersOpen = folded.open; });
  refresh();
  const news = summary.new ? el("p", { class: "news" }, newsText(summary), " ",
    el("button", { onclick: () => { filters = { ...emptyFilters(), copies: "new" }; render(); } }, t("onlyNew"))) : "";
  const help = el("details", { class: "syntax" }, el("summary", {}, t("syntax")),
    el("p", {}, el("code", {}, "t:creature  o:draw  r:rare  c:wu  s:fdn  f:historic  mv<=2  q<4  -t:land")),
    el("p", { class: "muted" }, t("syntaxNote")));
  const tip = localStorage.getItem("tip") ? "" : el("p", { class: "tip" }, t(matchMedia("(pointer: coarse)").matches ? "tipTouch" : "tip"), " ",
    el("button", { onclick: e => { localStorage.setItem("tip", "1"); e.target.parentElement.remove(); } }, t("gotIt")));
  return [status(), news, tip, bar, folded, help, count, grid, more];
}

/* ---- decks ---- */
// One line per format: allowed, or which cards stand in the way.
function legality(illegal) {
  const rows = Object.entries(illegal);
  if (!rows.length) return "";
  return el("ul", { class: "formats" }, rows.map(([format, cards]) => el("li", { class: cards.length ? "muted" : "" },
    el("strong", {}, FORMATS[format]), " ",
    !cards.length ? `✓ ${t("legal")}` : [`${t("notLegal")}: ${cards.slice(0, 4).join(", ")}`,
      cards.length > 4 ? el("button", { class: "link", onclick: e => {
        e.target.replaceWith(`, ${cards.slice(4).join(", ")}`);
      } }, ` +${cards.length - 4}`) : ""])));
}

function verdict(wildcards) {
  const needed = Object.values(wildcards).reduce((a, b) => a + b, 0);
  if (!needed) return el("p", { class: "verdict" }, t("complete"));
  const short = RARITY.slice(1).filter(r => wildcards[r] > summary.wildcards[r]);
  return el("p", { class: "verdict" }, t("toCraft", { n: needed }), " ",
    short.length ? [t("youAreShort"), " ", costs(Object.fromEntries(short.map(r => [r, wildcards[r] - summary.wildcards[r]])))]
                 : t("canCraftNow"));
}

function missingTable(missing) {
  if (!missing.cards.length) return "";  // the verdict above already says so
  return table(
    el("thead", {}, el("tr", {}, heading(t("card")), heading(t("rarity")), heading(t("set")),
                                 heading(t("have"), true), heading(t("need"), true))),
    el("tbody", {}, missing.cards.map(c => el("tr", {},
      el("th", { scope: "row" }, c.id ? el("button", { class: "link", onclick: () => openCard(c.id) }, c.name) : c.name),
      el("td", {}, el("span", { class: `gem ${c.rarity}` }, t(c.rarity))), el("td", {}, `${c.set} ${c.number}`),
      el("td", { class: "num" }, String(c.have)), el("td", { class: "num" }, String(c.need))))));
}

// Chance of drawing between `from` and `to` lands in seven cards (hypergeometric).
function handOdds(size, lands, from, to) {
  const choose = (n, k) => { let r = 1; for (let i = 0; i < k; i++) r *= (n - i) / (i + 1); return k > n ? 0 : r; };
  let chance = 0;
  for (let k = from; k <= to; k++) chance += choose(lands, k) * choose(size - lands, 7 - k) / choose(size, 7);
  return chance;
}

function deckStats(deck) {
  const lands = deck.cards.filter(c => c.types.includes("land"));
  const spells = deck.cards.filter(c => !c.types.includes("land"));
  const total = list => list.reduce((sum, c) => sum + c.count, 0);
  const curve = [0, 1, 2, 3, 4, 5, 6, 7].map(v => total(spells.filter(c => v === 7 ? c.cmc >= 7 : c.cmc === v)));
  const tallest = Math.max(1, ...curve);
  const columns = curve.map((n, v) => {
    const bar = el("b");
    bar.style.height = `${80 * n / tallest}px`;
    return el("li", {}, el("span", {}, String(n)), bar, el("span", { class: "muted" }, v === 7 ? "7+" : String(v)));
  });
  const faceLands = total(deck.cards.filter(c => c.land_face));
  const landCount = total(lands) + faceLands;
  const average = total(spells) ? spells.reduce((sum, c) => sum + c.cmc * c.count, 0) / total(spells) : 0;
  const sources = deck.colors.map(color => [color, total(deck.cards.filter(c => c.produces.includes(color)))]);
  return el("div", { class: "stats" },
    el("section", {}, el("h3", {}, t("curve")), el("ol", { class: "curve" }, columns),
      el("p", {}, `${t("avgValue")}: ${average.toFixed(2)}`)),
    el("section", {}, el("h3", {}, t("composition")),
      el("p", {}, `${t("lands")}: ${total(lands)}`), faceLands ? el("p", {}, t("faceLands", { n: faceLands })) : "",
      el("p", {}, `${t("spells")}: ${total(spells)}`),
      TYPES.filter(k => k !== "land").map(k => [k, total(spells.filter(c => c.types.includes(k)))])
        .filter(([, n]) => n).map(([k, n]) => el("p", { class: "muted" }, `${terms.types[k]}: ${n}`))),
    el("section", {}, el("h3", {}, t("sources")),
      sources.map(([color, n]) => el("p", {}, pip(color), ` ${terms.colors[color]}: ${n}`))),
    deck.size >= 7 ? el("section", {}, el("h3", {}, t("hand")),
      el("p", {}, `${t("handLands", { a: 2, b: 4 })}: ${Math.round(100 * handOdds(deck.size, landCount, 2, 4))}%`),
      el("p", { class: "muted" }, t("handNote"))) : "");
}

function sampleHand(deck) {
  const hand = el("div", { class: "grid", "aria-live": "polite" });
  const button = el("button", { onclick: () => {
    const pile = deck.cards.flatMap(c => Array(c.count).fill(c));
    for (let i = 0; i < 7 && i < pile.length; i++) {
      const j = i + Math.floor(Math.random() * (pile.length - i));
      [pile[i], pile[j]] = [pile[j], pile[i]];
    }
    hand.replaceChildren(...pile.slice(0, 7).map(c =>
      el("button", { class: "tile", onclick: () => openCard(c.id) }, art(c), hidden(c.name))));
  } }, t("draw"));
  return el("section", {}, el("p", {}, button), hand);
}

function deckRow(deck) {
  const body = el("div");
  const row = el("details", { class: "deck" },
    el("summary", {},
      el("strong", {}, deck.name), colorPips(deck.colors),
      el("span", { class: "muted" }, `${deck.size} ${t("cards")}`),
      deck.missing.cards.length ? costs(deck.missing.wildcards) : el("span", { class: "cost muted" }, t("complete"))),
    body);
  row.addEventListener("toggle", () => {
    if (!row.open || body.childElementCount) return;
    body.append(deck.missing.cards.length ? verdict(deck.missing.wildcards) : "", el("p", {}, copyButton(t("copyList"), deck.list)), legality(deck.illegal), deckStats(deck), sampleHand(deck));
    if (deck.missing.cards.length) body.append(el("h3", {}, t("missing")), missingTable(deck.missing));
    body.append(el("div", { class: "grid" }, deck.cards.map(c => cardTile(c, c.count, () => deck.cards.map(x => x.id)))));
  });
  return row;
}

const RARE_FIRST = ["mythic", "rare", "uncommon", "common"];
let draft = "";  // the pasted list survives a change of language or page
let deckFilter = { text: "", incomplete: false };
const savedLists = () => { try { return JSON.parse(localStorage.getItem("lists")) || []; } catch { return []; } };
const storeLists = lists => keep("lists", JSON.stringify(lists));
const analyze = text => api("/api/analyze", { method: "POST", headers: { "Content-Type": "application/json" },
                                             body: JSON.stringify({ text }) });
// Fewer rare and mythic wildcards first: they are the hardest to get.
const price = w => RARE_FIRST.reduce((sum, r, i) => sum + (w[r] || 0) * [1000000, 10000, 100, 1][i], 0);

function savedSection(input) {
  const box = el("div", { "aria-live": "polite" });
  async function draw() {
    const lists = savedLists();
    if (!lists.length) return box.replaceChildren(el("p", { class: "muted" }, t("noSaved")));
    const rows = await Promise.all(lists.map(async list => ({ ...list, answer: await analyze(list.text) })));
    rows.sort((a, b) => price(a.answer.missing.wildcards) - price(b.answer.missing.wildcards));
    box.replaceChildren(table(
      el("thead", {}, el("tr", {}, heading(t("listName")), heading(t("cards"), true), heading(t("need")), el("td"))),
      el("tbody", {}, rows.map(row => el("tr", {},
        el("th", { scope: "row" }, el("button", { class: "link", onclick: () => { input.value = draft = row.text; input.focus(); } }, row.name)),
        el("td", { class: "num" }, String(row.answer.total)),
        el("td", {}, row.answer.missing.cards.length ? costs(row.answer.missing.wildcards) : t("complete")),
        el("td", {}, el("button", { "aria-label": `${t("remove")} ${row.name}`, onclick: () => {
          const before = savedLists();
          storeLists(before.filter(l => l.name !== row.name)); draw();
          toast(t("listRemoved", { name: row.name }), t("undo"), () => {
            storeLists([...savedLists().filter(l => l.name !== row.name), before.find(l => l.name === row.name)]);
            draw();
          });
        } }, t("remove"))))))));
  }
  draw().catch(() => box.replaceChildren(el("p", { role: "alert" }, t("failed"))));
  return { box, draw };
}

function compareResult(answer, names) {
  const zone = (key, title) => answer[key].rows.length ? [el("h4", {}, title),
    table(el("thead", {}, el("tr", {}, heading(t("card")), heading(names[0], true), heading(names[1], true), heading(t("have"), true))),
      el("tbody", {}, answer[key].rows.map(c => el("tr", {},
        el("th", { scope: "row" }, c.id ? el("button", { class: "link", onclick: () => openCard(c.id) }, c.name) : c.name),
        [c.a, c.b, c.have].map(n => el("td", { class: "num" }, String(n)))))))] : [];
  const same = !answer.main.rows.length && !answer.side.rows.length;
  return [
    answer.unknown.length ? el("p", { class: "warn", role: "alert" }, `${t("unknown")} ${answer.unknown.join("; ")}`) : "",
    el("p", { class: "verdict" }, same ? t("sameLists") : t("inBoth", { n: answer.main.shared + answer.side.shared })),
    el("ul", { class: "formats" }, answer.wildcards.map((w, i) => el("li", {}, el("strong", {}, names[i]), " ",
      Object.keys(w).length ? costs(w) : t("complete")))),
    ...zone("main", t("mainZone")), ...zone("side", "Sideboard")].filter(Boolean);
}

function compareSection(decks) {
  const result = el("div", { "aria-live": "polite" });
  const picked = ["", ""];
  let choices = [], turn = 0;
  async function draw() {
    const mine = ++turn, lists = picked.map(key => choices.find(c => c.key === key));
    if (!lists[0] || !lists[1]) return result.replaceChildren();
    try {
      const answer = await api("/api/compare", { method: "POST", headers: { "Content-Type": "application/json" },
                                                 body: JSON.stringify({ a: lists[0].text, b: lists[1].text }) });
      if (mine === turn) result.replaceChildren(...compareResult(answer, lists.map(l => l.name)));
    } catch { if (mine === turn) result.replaceChildren(el("p", { role: "alert" }, t("failed"))); }
  }
  const bar = el("div", { class: "bar" });
  // Lists saved while the page is open join the menus when the section is opened.
  function fill() {
    choices = [...savedLists().map(l => ({ key: `list:${l.name}`, name: l.name, text: l.text })),
               ...decks.map(d => ({ key: `deck:${d.id}`, name: d.name, text: d.list }))];
    bar.replaceChildren(...["listA", "listB"].map((label, i) => select(t(label),
      [["", t(label)], ...choices.map(c => [c.key, c.name])],
      choices.some(c => c.key === picked[i]) ? picked[i] : "", value => { picked[i] = value; draw(); })));
    draw();
  }
  const section = el("details", { class: "paste" }, el("summary", {}, t("compareT")),
    el("p", { class: "muted" }, t("compareHint")), bar, result);
  section.addEventListener("toggle", () => { if (section.open) fill(); });
  return section;
}

async function decksPage() {
  const decks = await load("decks");
  const result = el("div", { "aria-live": "polite" });
  const input = el("textarea", { id: "list", placeholder: "4 Exquisite Blood\n4 Vito, Thorn of the Dusk Rose" });
  input.value = draft;
  input.addEventListener("input", () => { draft = input.value; });
  const button = el("button", { onclick: async () => {
    if (!input.value.trim()) return result.replaceChildren(el("p", { role: "alert" }, t("needInput")));
    button.disabled = true;
    try {
      const text = input.value;
      const answer = await analyze(text);
      const name = el("input", { type: "text", "aria-label": t("listName"), placeholder: t("listName"), maxlength: "60" });
      const save = el("button", { onclick: () => {
        let n = 1;
        while (savedLists().some(l => l.name === `${t("listWord")} ${n}`)) n++;
        const label = name.value.trim() || `${t("listWord")} ${n}`;
        storeLists([...savedLists().filter(l => l.name !== label), { name: label, text }]);
        saved.draw();
        toast(t("listSaved", { name: label }));
      } }, t("saveList"));
      result.replaceChildren(
        el("h3", {}, `${answer.total} ${t("cards")} `, costs(answer.missing.wildcards)),
        answer.unknown.length ? el("p", { class: "warn", role: "alert" }, `${t("unknown")} ${answer.unknown.join("; ")}`) : "",
        answer.total < 60 ? el("p", { class: "warn" }, t("underSixty")) : "",
        verdict(answer.missing.wildcards),
        el("div", { class: "bar" }, name, save), legality(answer.illegal), missingTable(answer.missing));
    } catch { result.replaceChildren(el("p", { role: "alert" }, t("failed"))); }
    button.disabled = false;
  } }, t("check"));
  const saved = savedSection(input);
  const paste = el("details", { class: "paste", open: !!draft || !decks.length },
    el("summary", {}, t("paste")),
    el("label", { for: "list", class: "muted" }, t("pasteHint")), input, button, result,
    el("h3", {}, t("savedLists")), el("p", { class: "muted" }, t("savedHint")), saved.box);
  const rows = decks.map(deck => ({ deck, row: deckRow(deck) }));
  const none = el("p", { class: "muted", role: "status" });
  const find = el("input", { type: "search", "aria-label": t("findDeck"), placeholder: t("findDeck") });
  const toBuild = el("input", { type: "checkbox" });
  find.value = deckFilter.text;
  toBuild.checked = deckFilter.incomplete;
  const narrow = () => {
    deckFilter = { text: find.value, incomplete: toBuild.checked };
    const wanted = find.value.trim().toLowerCase();
    for (const { deck, row } of rows) {
      row.hidden = !deck.name.toLowerCase().includes(wanted) || (toBuild.checked && !deck.missing.cards.length);
    }
    none.textContent = rows.some(r => !r.row.hidden) ? "" : t("noDeck");
  };
  find.addEventListener("input", narrow);
  toBuild.addEventListener("change", narrow);
  if (decks.length) narrow();
  return [paste, compareSection(decks), el("h3", {}, t("yourDecks")),
          ...(decks.length ? [el("div", { class: "bar" }, find, el("label", {}, toBuild, " ", t("onlyIncomplete"))),
                              none, el("div", {}, rows.map(r => r.row))]
                           : [el("p", {}, t("noLog"))])];
}

/* ---- plan several decks ---- */
const readPlan = () => { try { return new Set(JSON.parse(localStorage.getItem("plan")) || []); } catch { return new Set(); } };

function planResult(plan) {
  const need = plan.combined.wildcards;
  const unread = plan.unknown.length ? el("p", { role: "alert" }, `${t("unknown")} ${plan.unknown.join("; ")}`) : "";
  const rarities = RARITY.slice(1).filter(r => need[r]);
  if (!rarities.length) return [unread, unread ? "" : el("p", {}, t("complete"))];
  const first = plan.order.find(step => step.cards.length);
  const advice = first ? el("section", { class: "advice" },
      el("h3", {}, t("adviceFirst", { d: first.name })),
      el("ul", {}, first.cards.map(c => el("li", {}, `${c.need} × `,
        el("button", { class: "link", onclick: () => openCard(c.id) }, c.name), " ",
        el("span", { class: `gem ${c.rarity}` }, t(c.rarity))))),
      copyButton(t("copyCards"), first.cards.map(c => `${c.need} ${c.english}`).join("\n")))
    : plan.closest ? el("p", { class: "advice" }, t("adviceClosest", { d: plan.closest.name }), " ", costs(plan.closest.short)) : "";
  return [unread, verdict(need), advice,
    table(el("thead", {}, el("tr", {}, heading(t("rarity")), heading(t("needed"), true),
        heading(t("youHave"), true), heading(t("need"), true))),
      el("tbody", {}, rarities.map(r => el("tr", {},
        el("th", { scope: "row" }, el("span", { class: `gem ${r}` }, t(r))),
        el("td", { class: "num" }, String(need[r])), el("td", { class: "num" }, String(summary.wildcards[r])),
        el("td", { class: "num" }, String(Math.max(0, need[r] - summary.wildcards[r]))))))),
    el("h3", {}, t("planOrder")),
    plan.order.length
      ? el("ol", {}, plan.order.map(step => el("li", {}, el("strong", {}, step.name), " ",
          Object.keys(step.wildcards).length ? costs(step.wildcards) : el("span", { class: "muted" }, t("complete")))))
      : el("p", {}, t("planNone")),
    plan.unreachable.length ? el("p", { class: "muted" }, `${t("planBlocked")}: ${plan.unreachable.join(", ")}`) : "",
    el("h3", {}, t("toMake")), el("p", { class: "muted" }, t("sharedHint")),
    table(el("thead", {}, el("tr", {}, heading(t("card")), heading(t("rarity")), heading(t("need"), true),
        heading(t("usedBy")))),
      el("tbody", {}, plan.combined.cards.map(c => el("tr", {},
        el("th", { scope: "row" }, c.id ? el("button", { class: "link", onclick: () => openCard(c.id) }, c.name) : c.name),
        el("td", {}, el("span", { class: `gem ${c.rarity}` }, t(c.rarity))),
        el("td", { class: "num" }, String(c.need)), el("td", {}, c.decks.join(", "))))))];
}

async function planPage() {
  const decks = await load("decks");
  const choices = [
    ...savedLists().map(l => ({ key: `list:${l.name}`, name: l.name, text: l.text })),
    ...decks.filter(d => d.missing.cards.length).map(d => ({ key: `deck:${d.id}`, name: d.name, text: d.list }))];
  if (!choices.length) return [el("p", {}, t(decks.length ? "planEmpty" : "noSaved")), el("p", {}, el("a", { href: "#decks" }, t("paste")))];
  const chosen = readPlan(), result = el("div", { "aria-live": "polite" });
  let turn = 0;
  async function draw() {
    const lists = choices.filter(c => chosen.has(c.key)).map(({ name, text }) => ({ name, text }));
    const mine = ++turn;
    if (!lists.length) return result.replaceChildren(el("p", { class: "muted" }, t("planPick")));
    try {
      const plan = await api("/api/plan", { method: "POST", headers: { "Content-Type": "application/json" },
                                            body: JSON.stringify({ lists }) });
      if (mine === turn) result.replaceChildren(...planResult(plan).filter(Boolean));
    } catch { if (mine === turn) result.replaceChildren(el("p", { role: "alert" }, t("failed"))); }
  }
  const boxes = choices.map(choice => {
    const box = el("input", { type: "checkbox", onchange: e => {
      e.target.checked ? chosen.add(choice.key) : chosen.delete(choice.key);
      keep("plan", JSON.stringify([...chosen]));
      draw();
    } });
    box.checked = chosen.has(choice.key);
    return el("label", {}, box, " ", choice.name);
  });
  draw();
  return [el("p", { class: "muted" }, t("planHint")),
          el("fieldset", { class: "choices" }, el("legend", {}, t("planPick")), boxes), result];
}

/* ---- picture of the collection ---- */
async function sharePicture() {
  const [cards, sets] = await Promise.all([load("cards"), load("sets")]);
  const canvas = el("canvas", { width: "1200", height: "630", class: "share", role: "img" });
  const pen = canvas.getContext("2d");
  const style = getComputedStyle(document.documentElement);
  const color = name => style.getPropertyValue(`--${name}`).trim();
  const text = (value, x, y, size, fill = color("ink"), align = "left") => {
    pen.fillStyle = fill; pen.textAlign = align;
    pen.font = `600 ${size}px ${size > 30 ? color("title") : "system-ui, sans-serif"}`;
    pen.fillText(value, x, y);
  };
  const number = n => n.toLocaleString(lang);
  const playsets = new Set(cards.filter(c => c.owned >= 4 && c.rarity !== "basic").map(c => c.english)).size;
  pen.fillStyle = color("felt"); pen.fillRect(0, 0, 1200, 630);
  text("Wildledger", 60, 90, 54);
  const figures = [[summary.total, t("imgCopies")], [summary.unique, t("imgCards")], [playsets, t("imgPlaysets")]];
  figures.forEach(([value, label], i) => {
    text(number(value), 60, 205 + i * 130, 68);
    text(label, 62, 240 + i * 130, 24, color("muted"));
  });
  // A set of a handful of cards is easy to "complete": keep the real ones.
  const best = sets.filter(s => s.have && s.total >= 200).slice(0, 6);
  text(t("imgSets"), 520, 150, 24, color("muted"));
  best.forEach((s, i) => {
    const y = 200 + i * 62, share = s.have / s.total;
    const name = setName(s.set);
    text(name.length > 40 ? `${name.slice(0, 39)}…` : name, 520, y, 24);
    text(`${Math.round(100 * share)}%`, 1140, y, 24, color("ink"), "right");
    pen.fillStyle = color("sleeve"); pen.fillRect(520, y + 12, 620, 10);
    pen.fillStyle = color("rare"); pen.fillRect(520, y + 12, 620 * share, 10);
  });
  text(t("imgFooter"), 60, 600, 18, color("muted"));
  canvas.setAttribute("aria-label", [...figures.map(([v, l]) => `${number(v)} ${l}`),
    ...best.map(s => `${setName(s.set)} ${Math.round(100 * s.have / s.total)}%`)].join(", "));
  const save = el("button", { onclick: () => canvas.toBlob(blob => {
    if (desktop) return saveWith("save_image", async () => ({ bytes: [...new Uint8Array(await blob.arrayBuffer())] }));
    const link = el("a", { href: URL.createObjectURL(blob), download: "wildledger.png" });
    link.click();
    toast(t("downloading"));
    setTimeout(() => URL.revokeObjectURL(link.href), 1000);
  }) }, t("saveImage"));
  return [el("h3", {}, t("shareTitle")), el("p", { class: "muted" }, t("shareHint")), canvas, el("p", {}, save)];
}

/* ---- sets, export, guide ---- */
// The page's security policy forbids style attributes, so the width is set from code.
function meter(share) {
  const bar = el("b");
  bar.style.width = `${share}%`;
  return el("div", { class: "meter", "aria-hidden": "true" }, bar);
}

const setLink = code => el("a", { href: `#sets/${encodeURIComponent(code)}` }, `${setName(code)} (${code})`);
let setFilter = { missing: true, rarity: "" };
async function oneSet(code) {
  const cards = await load(`set/${encodeURIComponent(code)}`);
  const grid = el("div", { class: "grid" }), count = el("p", { class: "verdict", role: "status" });
  const copyBox = el("p");
  const lacking = c => Math.max(0, 4 - c.owned);
  const onlyMissing = el("input", { type: "checkbox", onchange: e => { setFilter.missing = e.target.checked; draw(); } });
  onlyMissing.checked = setFilter.missing;
  function draw() {
    const inRarity = cards.filter(c => !setFilter.rarity || c.rarity === setFilter.rarity);
    const wanted = inRarity.filter(lacking);
    const list = setFilter.missing ? wanted : inRarity;
    count.textContent = wanted.length
      ? t("setMissing", { n: wanted.reduce((sum, c) => sum + lacking(c), 0), m: wanted.length }) : t("complete");
    copyBox.replaceChildren(...(wanted.length
      ? [copyButton(t("copyMissing"), wanted.map(c => `${lacking(c)} ${c.english}`).join("\n"))] : []));
    const ids = list.map(c => c.id);
    grid.replaceChildren(...list.map(c => cardTile(c, 0, () => ids)));
  }
  draw();
  return [el("p", {}, el("a", { href: "#sets" }, "← ", t("allSets"))),
    el("h3", {}, `${setName(code)} (${code})`), el("p", { class: "muted" }, t("setHint")),
    el("div", { class: "bar" },
      select(t("rarity"), [["", t("allRarities")], ...RARITY.slice(1).map(r => [r, t(r)])], setFilter.rarity,
             value => { setFilter.rarity = value; draw(); }),
      el("label", {}, onlyMissing, " ", t("onlyMissingCards"))),
    count, copyBox, grid];
}

async function setsPage() {
  const code = location.hash.split("/")[1];
  if (code) return oneSet(decodeURIComponent(code));
  const sets = await load("sets");
  // Unopened packs, the set with most rares still to find first.
  const packs = Object.entries(summary.packs)
    .map(([code, n]) => ({ code, n, row: sets.find(s => s.set === code) })).filter(p => p.row)
    .map(p => {
      const left = r => p.row.rarities[r] ? p.row.rarities[r][1] - p.row.rarities[r][0] : 0;
      return { ...p, rare: left("rare"), mythic: left("mythic") };
    }).sort((a, b) => b.rare + b.mythic - a.rare - a.mythic);
  const best = packs[0] && packs[0].rare + packs[0].mythic ? packs[0] : null;
  const advice = packs.length ? [el("h3", {}, t("yourPacks")),
    best ? el("p", { class: "verdict" }, t("openFirst", { s: setName(best.code), n: best.rare + best.mythic })) : "",
    el("p", { class: "muted" }, t("packsHint")),
    table(el("thead", {}, el("tr", {}, heading(t("set")), heading(t("packs"), true),
        heading(`${t("rare")}: ${t("toFind")}`, true), heading(`${t("mythic")}: ${t("toFind")}`, true))),
      el("tbody", {}, packs.map(p => el("tr", {}, el("th", { scope: "row" }, setLink(p.code)),
        el("td", { class: "num" }, String(p.n)), el("td", { class: "num" }, String(p.rare)),
        el("td", { class: "num" }, String(p.mythic)))))),
    el("h3", {}, t("sets"))] : [];
  const row = s => {
    const share = 100 * s.have / s.total;
    return el("tr", {}, el("th", { scope: "row" }, setLink(s.set)),
      el("td", { class: "num" }, `${share.toFixed(0)}%`), el("td", { class: "wide" }, meter(share)),
      RARITY.slice(1).map(r => el("td", { class: "num" }, s.rarities[r] ? `${s.rarities[r][0]}/${s.rarities[r][1]}` : "")));
  };
  const started = sets.filter(s => s.have), untouched = sets.filter(s => !s.have);
  const body = el("tbody", {}, (started.length ? started : sets).map(row));
  const all = started.length && untouched.length
    ? el("button", { class: "more", onclick: () => { body.append(...untouched.map(row)); all.remove(); } },
        t("showUntouched", { n: untouched.length })) : "";
  return [status(), ...advice, el("p", { class: "muted" }, t("completion")),
    table(el("thead", {}, el("tr", {}, heading(t("set")), heading("%", true), el("td"),
        RARITY.slice(1).map(r => heading(el("span", { class: `gem ${r}` }, t(r)), true)))), body),
    all];
}

async function saveWith(command, args) {
  try {
    if (await desktop.invoke(command, await args())) toast(t("saved"));
  } catch {
    toast(t("errFailed"));
  }
}

async function exportPage() {
  const link = (kind, label) => desktop
    ? el("button", { class: "button", onclick: () => saveWith("save_export", async () => ({ kind, lang })) }, label)
    : el("a", { class: "button", href: `/export/${kind}?lang=${lang}`, download: true,
                                                  onclick: () => toast(t("downloading")) }, label);
  return [status(), el("h3", {}, t("exportTitle")),
    el("div", { class: "bar" }, link("xlsx", t("excel")), link("csv", "CSV"), link("json", "JSON"), link("txt", t("arenaText"))),
    ...(summary.updated ? await sharePicture() : [])];
}

async function guidePage() {
  return [desktop ? el("p", {}, el("button", { class: "button", onclick: () => {
    keep("toured", "0");
    updated = false;
    location.hash = "collection";
  } }, t("tourAgain"))) : "", el("dl", {}, ["Read", "Wild", "Rarity", "Copies", "Vault", "Mana", "Print", "Formats"].flatMap(k =>
    [el("dt", {}, t(`g${k}T`)), el("dd", {}, t(`g${k}`))]))];
}

/* ---- shell ---- */
const VIEWS = { collection: collectionPage, decks: decksPage, plan: planPage, sets: setsPage, export: exportPage, guide: guidePage };
let drawing = 0;
// "#sets/ZNR" opens one set, so the browser's back button returns to the list.
const current = () => {
  const [page] = location.hash.slice(1).split("/");
  return PAGES.includes(page) ? page : "collection";
};

/* ---- version ---- */
const VERSION = "0.1.1";
// Only a plain x.y.z from the releases page counts; anything else is ignored.
function newer(tag, current) {
  const parts = v => (/^v?(\d+)\.(\d+)\.(\d+)$/.exec(v) || []).slice(1).map(Number);
  const a = parts(tag), b = parts(current);
  const at = a.findIndex((n, i) => n !== b[i]);
  return at >= 0 && a[at] > b[at];
}
/* end of version */

let latest = "";
function footer() {
  const notice = document.getElementById("notice");
  notice.replaceChildren(el("p", {}, t("notice")), el("p", {}, `Wildledger ${VERSION}`, latest
    ? [" · ", t("newVersion", { n: latest }), " ", el("button", { class: "link", onclick: openReleases }, t("getVersion"))]
    : ""));
}
const openReleases = () => desktop.invoke("open_releases").catch(() => toast(t("openFailed")));
// Asked once when the app opens. No answer (offline, no release yet) means silence.
async function checkUpdate() {
  try {
    const answer = await fetch("https://api.github.com/repos/gasparegas/wildledger/releases/latest",
                               { signal: AbortSignal.timeout?.(5000) });
    const tag = (await answer.json()).tag_name;
    if (!answer.ok || !newer(tag, VERSION)) return;
    latest = tag.replace(/^v/, "");
    footer();
    toast(t("newVersion", { n: latest }), t("getVersion"), openReleases);
  } catch { /* try again next time */ }
}

async function render(moveFocus) {
  const turn = ++drawing, tab = current();
  document.documentElement.lang = lang;
  document.title = `${t(tab)} – Wildledger`;
  document.getElementById("skip").textContent = t("skip");
  document.getElementById("lang").setAttribute("aria-label", t("language"));
  footer();
  document.getElementById("top").textContent = t("toTop");
  for (const link of document.querySelectorAll("#tabs a")) {
    link.textContent = t(link.dataset.page);
    link.setAttribute("aria-current", link.dataset.page === tab ? "page" : "false");
  }
  const page = document.getElementById("page");
  if (desktop) reader = await desktop.invoke("reader_status").catch(() => reader);
  if (turn !== drawing) return;
  if (desktop && !localStorage.getItem("seen")) {
    page.replaceChildren(...welcome());
    return;
  }
  if (touring() && tab === "collection") {
    await showTour(page, turn);
    return;
  }
  const title = el("h2", { tabindex: "-1" }, t(tab));
  page.replaceChildren(title, el("p", { class: "muted", role: "status" }, t("loading")));
  if (moveFocus) title.focus();
  try {
    summary ??= await api("/api/summary");
    terms = await load("terms");
    namesAsked ??= loadSetNames();
    await Promise.race([namesAsked, new Promise(done => setTimeout(done, 1500))]);
    document.getElementById("purse").replaceChildren(el("span", { class: "muted" }, t("wildcards")),
      ...RARITY.slice(1).map(r => gem(r, summary.wildcards[r])));
    const content = await VIEWS[tab]();
    if (turn === drawing) { page.replaceChildren(title, ...content); if (moveFocus) title.focus(); }
  } catch (error) {
    const problem = error.message === "no_database" ? "noDatabase" : "failed";
    page.replaceChildren(title, el("p", { role: "alert" }, t(problem)),
      el("button", { class: "button", onclick: () => render(true) }, t("retry")));
  }
}

const picker = document.getElementById("lang");
picker.append(...Object.entries(LANGS).map(([code, name]) => el("option", { value: code, lang: code }, name)));
picker.value = lang;
picker.addEventListener("change", () => {
  lang = picker.value;
  localStorage.setItem("lang", lang);
  render();
});
addEventListener("hashchange", () => render(true));
addEventListener("keydown", e => {
  const search = document.querySelector('input[type="search"]');
  if (e.key !== "/" || !search || dialog.open || e.target.closest("input, textarea, select")) return;
  e.preventDefault();
  search.focus();
});

const upButton = document.getElementById("top");
addEventListener("scroll", () => { upButton.hidden = scrollY < 900; }, { passive: true });
upButton.addEventListener("click", () => {
  scrollTo(0, 0);
  document.getElementById("page").focus();
});

// A scan run while the page is open shows up by itself. Nothing moves until you ask.
setInterval(async () => {
  if (!summary || document.hidden || updating) return;
  let fresh;
  try { fresh = await api("/api/summary"); } catch { return; }
  if (fresh.updated === summary.updated) return;
  summary = fresh;
  for (const key of Object.keys(cache)) delete cache[key];
  toast(fresh.new ? newsText(fresh) : t("freshData"), t("show"), () => render());
}, 15000);
document.getElementById("skip").addEventListener("click", e => {
  e.preventDefault();
  document.getElementById("page").focus();
});
recall().then(() => render());
if (desktop) checkUpdate();
