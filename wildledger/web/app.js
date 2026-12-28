"use strict";
const RARITY = ["basic", "common", "uncommon", "rare", "mythic"];
const COLORS = ["W", "U", "B", "R", "G"];
const TYPES = ["creature", "instant", "sorcery", "enchantment", "artifact", "planeswalker", "battle", "land"];
const LANGS = { en: "English", it: "Italiano", fr: "Français", de: "Deutsch", es: "Español", pt: "Português", ja: "日本語", ko: "한국어" };
const PAGE_SIZE = 40;
// Arena set codes that Scryfall spells differently.
const SCRYFALL_SETS = { DAR: "dom", CONF: "con" };
const PAGES = ["collection", "decks", "sets", "export", "guide"];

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
  const response = await fetch(`${path}?lang=${lang}`, options);
  const body = await response.json();
  if (!response.ok) throw new Error(body.error);
  return body;
}
const load = name => cache[`${name}:${lang}`] ??= api(`/api/${name}`);

const setName = code => setNames[(SCRYFALL_SETS[code] || code).toLowerCase()] || code;
async function loadSetNames() {
  try {
    const body = await (await fetch("https://api.scryfall.com/sets")).json();
    setNames = Object.fromEntries(body.data.map(s => [s.code, s.name]));
  } catch { /* offline: set codes are shown instead */ }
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
    else image.remove();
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

function ownership(owned) {
  return el("span", { class: "marks" },
    el("span", { "aria-hidden": "true" }, owned > 4 ? "" : [0, 1, 2, 3].map(i => el("i", { class: i < owned ? "on" : "" }))),
    el("span", { class: "tally" }, owned > 4 ? `×${owned}` : `${owned}/4`), hidden(t("ownedOf", { n: owned })));
}

function cardTile(card, inDeck) {
  const owned = inDeck ? card.owned : card.count;
  return el("button", { class: `tile ${card.rarity}`, onclick: () => openCard(card.id) },
    art(card), hidden(card.name),
    inDeck ? el("span", { class: "indeck" }, t("inDeck", { n: inDeck })) : "",
    ownership(owned));
}

function select(label, options, value, onchange) {
  const node = el("select", { "aria-label": label, onchange: e => onchange(e.target.value) },
    options.map(([v, text]) => el("option", { value: v }, text)));
  node.value = value;
  return node;
}

function copyButton(label, text) {
  const button = el("button", { onclick: async () => {
    await navigator.clipboard.writeText(text);
    button.textContent = t("copied");
  } }, label);
  return button;
}

// Wide tables scroll inside their own box instead of stretching the page.
const table = (...content) => el("div", { class: "scroll", tabindex: "0" }, el("table", {}, ...content));
const heading = (label, numeric) => el("th", { scope: "col", class: numeric ? "num" : "" }, label);

function updateHelp(open) {
  return el("details", { class: "update", open },
    el("summary", {}, t("howUpdate")),
    el("p", {}, t("empty")), el("p", {}, el("code", {}, summary.scan_command)),
    copyButton(t("copy"), summary.scan_command), el("p", { class: "muted" }, t("updateWhy")));
}
function status() {
  if (!summary.updated) return updateHelp(true);
  const date = new Date(summary.updated * 1000).toLocaleString(lang, { dateStyle: "medium", timeStyle: "short" });
  return el("div", {}, el("p", { class: "muted" }, t("updated", { d: date })), updateHelp(false));
}

/* ---- card dialog ---- */
const dialog = document.getElementById("card");
dialog.addEventListener("click", e => { if (e.target === dialog) dialog.close(); });

async function openCard(id) {
  const card = await api(`/api/card/${id}`);
  const short = Math.max(0, 4 - card.owned);
  const picture = art(card);
  dialog.replaceChildren(
    el("form", { method: "dialog", class: "close" }, el("button", {}, t("close"))),
    el("div", { class: "detail" }, picture,
      el("div", {},
        card.faces.map((face, i) => el("section", {},
          el(i ? "h3" : "h2", { id: i ? false : "card-name" }, face.name, " ", face.cost ? manaCost(face.cost) : ""),
          el("p", { class: "muted" }, face.type_line, face.power ? ` · ${face.power}/${face.toughness}` : ""),
          face.rules.map(line => el("p", { class: "rules" }, line)))),
        lang !== "en" && card.english !== card.name ? el("p", { class: "muted", lang: "en" }, card.english) : "",
        el("p", {}, el("span", { class: `gem ${card.rarity}` }, t(card.rarity)), " · ", t("youOwn", { n: card.owned })),
        short && card.cheapest && card.cheapest !== "basic"
          ? el("p", {}, t("toPlayset", { n: short, r: t(card.cheapest) })) : "",
        el("h3", {}, t("printings")),
        table(el("thead", {}, el("tr", {}, heading(t("set")), heading(t("number"), true),
                                      heading(t("rarity")), heading(t("have"), true))),
          el("tbody", {}, card.printings.map(p => el("tr", {},
            el("td", {}, `${setName(p.set)} (${p.set})`), el("td", { class: "num" }, p.number),
            el("td", {}, t(p.rarity)), el("td", { class: "num" }, String(p.count)))))))));
  dialog.showModal();
}

/* ---- collection ---- */
const emptyFilters = () => ({ text: "", colors: [], set: "", rarity: "", type: "", value: "", copies: "", sort: "name" });
let filters = emptyFilters();

async function collectionPage() {
  const cards = await load("cards");
  let limit = PAGE_SIZE, drawn = 0, list = [];
  const count = el("p", { class: "muted", role: "status" });
  const grid = el("div", { class: "grid" });
  const more = el("button", { class: "more", onclick: () => { limit += PAGE_SIZE; draw(); } }, t("more"));

  function refresh() {
    const matches = matcher(filters.text.trim(), terms.types);
    const wanted = filters.colors;
    list = cards.filter(c =>
      matches(c) &&
      (!wanted.length || wanted.some(w => w === "C" ? !c.colors.length : w === "M" ? c.colors.length > 1 : c.colors.includes(w))) &&
      (!filters.set || c.set === filters.set) && (!filters.rarity || c.rarity === filters.rarity) &&
      (!filters.type || c.types.includes(filters.type)) &&
      (filters.value === "" || (filters.value === "7" ? c.cmc >= 7 : c.cmc === Number(filters.value))) &&
      (!filters.copies || (filters.copies === "full") === (c.count >= 4)));
    const byName = (a, b) => a.name.localeCompare(b.name, lang);
    list.sort({ name: byName, cost: (a, b) => a.cmc - b.cmc || byName(a, b),
                rarity: (a, b) => RARITY.indexOf(b.rarity) - RARITY.indexOf(a.rarity) || byName(a, b) }[filters.sort]);
    count.textContent = list.length
      ? t("shown", { n: list.length, c: list.reduce((sum, c) => sum + c.count, 0) }) : t("nothing");
    limit = PAGE_SIZE; drawn = 0; grid.replaceChildren(); draw();
  }
  function draw() {
    grid.append(...list.slice(drawn, limit).map(c => cardTile(c)));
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
       COLORS.map(c => colorToggle(c, terms.colors[c])), colorToggle("C", terms.colors.C), colorToggle("M", t("multicolor"))),
    select(t("allTypes"), [["", t("allTypes")], ...TYPES.map(k => [k, terms.types[k]])], filters.type, set("type")),
    select(t("manaValue"), [["", t("allCosts")], ...[0, 1, 2, 3, 4, 5, 6, 7].map(n => [String(n), `${t("manaValue")} ${n === 7 ? "7+" : n}`])], filters.value, set("value")),
    select(t("rarity"), [["", t("allRarities")], ...RARITY.slice(1).map(r => [r, t(r)])], filters.rarity, set("rarity")),
    select(t("set"), [["", t("allSets")], ...sets.map(s => [s, `${setName(s)} (${s})`])], filters.set, set("set")),
    select(t("have"), [["", t("allCopies")], ["full", t("playset")], ["less", t("incomplete")]], filters.copies, set("copies")),
    select(t("byName"), [["name", t("byName")], ["cost", t("byCost")], ["rarity", t("byRarity")]], filters.sort, set("sort")),
    el("button", { onclick: () => { filters = emptyFilters(); render(); } }, t("reset")));
  refresh();
  const help = el("details", { class: "syntax" }, el("summary", {}, t("syntax")),
    el("p", {}, el("code", {}, "t:creature  o:draw  r:rare  c:wu  s:fdn  mv<=2  q<4  -t:land")),
    el("p", { class: "muted" }, t("syntaxNote")));
  return [status(), bar, help, count, grid, more];
}

/* ---- decks ---- */
function missingTable(missing) {
  if (!missing.cards.length) return el("p", {}, t("complete"));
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
    const list = "Deck\n" + deck.cards.map(c => `${c.count} ${c.english.split(" //")[0]} (${c.set}) ${c.number}`).join("\n");
    body.append(el("p", {}, copyButton(t("copyList"), list)), deckStats(deck), sampleHand(deck));
    if (deck.missing.cards.length) body.append(el("h3", {}, t("missing")), missingTable(deck.missing));
    body.append(el("div", { class: "grid" }, deck.cards.map(c => cardTile(c, c.count))));
  });
  return row;
}

async function decksPage() {
  const decks = await load("decks");
  const result = el("div", { "aria-live": "polite" });
  const input = el("textarea", { id: "list", placeholder: "4 Exquisite Blood\n4 Vito, Thorn of the Dusk Rose" });
  const button = el("button", { onclick: async () => {
    if (!input.value.trim()) return result.replaceChildren(el("p", { role: "alert" }, t("needInput")));
    button.disabled = true;
    try {
      const answer = await api("/api/analyze", { method: "POST", headers: { "Content-Type": "application/json" },
                                                 body: JSON.stringify({ text: input.value }) });
      result.replaceChildren(
        el("h3", {}, `${answer.total} ${t("cards")} `, costs(answer.missing.wildcards)),
        missingTable(answer.missing),
        answer.unknown.length ? el("p", {}, `${t("unknown")} ${answer.unknown.join("; ")}`) : "");
    } catch { result.replaceChildren(el("p", { role: "alert" }, t("failed"))); }
    button.disabled = false;
  } }, t("check"));
  return [el("h3", {}, t("yourDecks")),
          decks.length ? el("div", {}, decks.map(deckRow)) : el("p", {}, t("noLog")),
          el("h3", {}, t("paste")), el("label", { for: "list", class: "muted" }, t("pasteHint")), input, button, result];
}

/* ---- sets, export, guide ---- */
// The page's security policy forbids style attributes, so the width is set from code.
function meter(share) {
  const bar = el("b");
  bar.style.width = `${share}%`;
  return el("div", { class: "meter", "aria-hidden": "true" }, bar);
}

async function setsPage() {
  const sets = await load("sets");
  return [status(), el("p", { class: "muted" }, t("completion")),
    table(
      el("thead", {}, el("tr", {}, heading(t("set")), el("td"),
        RARITY.slice(1).map(r => heading(el("span", { class: `gem ${r}` }, t(r)), true)), heading("%", true))),
      el("tbody", {}, sets.map(s => {
        const share = 100 * s.have / s.total;
        return el("tr", {}, el("th", { scope: "row" }, `${setName(s.set)} (${s.set})`),
          el("td", { class: "wide" }, meter(share)),
          RARITY.slice(1).map(r => el("td", { class: "num" }, s.rarities[r] ? `${s.rarities[r][0]}/${s.rarities[r][1]}` : "")),
          el("td", { class: "num" }, share.toFixed(0)));
      })))];
}

async function exportPage() {
  const link = (kind, label) => el("a", { class: "button", href: `/export/${kind}?lang=${lang}`, download: true }, label);
  return [status(), el("h3", {}, t("exportTitle")),
    el("div", { class: "bar" }, link("xlsx", t("excel")), link("csv", "CSV"), link("json", "JSON"), link("txt", t("arenaText")))];
}

async function guidePage() {
  return [el("dl", {}, ["Wild", "Rarity", "Copies", "Vault", "Mana", "Print", "Formats"].flatMap(k =>
    [el("dt", {}, t(`g${k}T`)), el("dd", {}, t(`g${k}`))]))];
}

/* ---- shell ---- */
const VIEWS = { collection: collectionPage, decks: decksPage, sets: setsPage, export: exportPage, guide: guidePage };
let drawing = 0;
const current = () => PAGES.includes(location.hash.slice(1)) ? location.hash.slice(1) : "collection";

async function render(moveFocus) {
  const turn = ++drawing, tab = current();
  document.documentElement.lang = lang;
  document.title = `${t(tab)} – Wildledger`;
  document.getElementById("skip").textContent = t("skip");
  document.getElementById("lang").setAttribute("aria-label", t("language"));
  document.getElementById("notice").textContent = t("notice");
  for (const link of document.querySelectorAll("#tabs a")) {
    link.textContent = t(link.dataset.page);
    link.setAttribute("aria-current", link.dataset.page === tab ? "page" : "false");
  }
  const page = document.getElementById("page");
  const title = el("h2", { tabindex: "-1" }, t(tab));
  page.replaceChildren(title, el("p", { class: "muted", role: "status" }, t("loading")));
  if (moveFocus) title.focus();
  try {
    summary ??= await api("/api/summary");
    terms = await load("terms");
    if (!Object.keys(setNames).length) await loadSetNames();
    document.getElementById("purse").replaceChildren(el("span", { class: "muted" }, t("wildcards")),
      ...RARITY.slice(1).map(r => gem(r, summary.wildcards[r])));
    const content = await VIEWS[tab]();
    if (turn === drawing) { page.replaceChildren(title, ...content); if (moveFocus) title.focus(); }
  } catch {
    page.replaceChildren(title, el("p", { role: "alert" }, t("failed")));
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
document.getElementById("skip").addEventListener("click", e => {
  e.preventDefault();
  document.getElementById("page").focus();
});
render();
