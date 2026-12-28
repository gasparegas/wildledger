"use strict";
const TEXT = {
  en: {
    collection: "Collection", decks: "Decks", sets: "Sets", export: "Export",
    search: "Search by name", allColors: "All colours", colorless: "Colourless", allSets: "All sets",
    allRarities: "All rarities", allTypes: "All types", common: "Common", uncommon: "Uncommon",
    rare: "Rare", mythic: "Mythic", creature: "Creature", instant: "Instant", sorcery: "Sorcery",
    enchantment: "Enchantment", artifact: "Artifact", planeswalker: "Planeswalker", land: "Land",
    byName: "Sort by name", byCost: "Sort by mana cost", byRarity: "Sort by rarity",
    shown: "{n} cards, {c} copies", more: "Show more", loading: "Loading…",
    empty: "No collection yet. Keep Arena open, then run this in a terminal and reload the page:",
    updated: "Collection read on {d}.", again: "To update it, run:",
    noLog: "No decks found. In Arena turn on Options, Account, Detailed Logs, then restart the game.",
    paste: "Check a deck list", pasteHint: "Paste a list copied from Arena or a deck site.",
    check: "Check what I'm missing", complete: "You own every card.", missing: "You are missing",
    unknown: "Lines not recognised:", cards: "cards", card: "Card", need: "Missing", have: "Owned",
    yourDecks: "Your decks", completion: "Copies owned out of four of each card.", set: "Set",
    exportTitle: "Export your collection", excel: "Excel (.xlsx)", csv: "CSV", json: "JSON",
    arena: "Deck-builder text", wildcards: "Wildcards",
    notice: "Wildledger is unofficial Fan Content permitted under the Fan Content Policy. Not approved/endorsed by Wizards. Portions of the materials used are property of Wizards of the Coast. ©Wizards of the Coast LLC. Card images come from Scryfall."
  },
  it: {
    collection: "Collezione", decks: "Mazzi", sets: "Set", export: "Esporta",
    search: "Cerca per nome", allColors: "Tutti i colori", colorless: "Incolore", allSets: "Tutti i set",
    allRarities: "Tutte le rarità", allTypes: "Tutti i tipi", common: "Comune", uncommon: "Non comune",
    rare: "Rara", mythic: "Mitica", creature: "Creatura", instant: "Istantaneo", sorcery: "Stregoneria",
    enchantment: "Incantesimo", artifact: "Artefatto", planeswalker: "Planeswalker", land: "Terra",
    byName: "Ordina per nome", byCost: "Ordina per costo", byRarity: "Ordina per rarità",
    shown: "{n} carte, {c} copie", more: "Mostra altre", loading: "Caricamento…",
    empty: "Non ho ancora la tua collezione. Tieni Arena aperto, lancia questo nel terminale e ricarica la pagina:",
    updated: "Collezione letta il {d}.", again: "Per aggiornarla lancia:",
    noLog: "Nessun mazzo trovato. In Arena attiva Opzioni, Account, Registri dettagliati, poi riavvia il gioco.",
    paste: "Controlla una lista", pasteHint: "Incolla una lista copiata da Arena o da un sito di mazzi.",
    check: "Vedi cosa mi manca", complete: "Hai tutte le carte.", missing: "Ti mancano",
    unknown: "Righe non riconosciute:", cards: "carte", card: "Carta", need: "Mancano", have: "Possiedi",
    yourDecks: "I tuoi mazzi", completion: "Copie possedute su quattro per ogni carta.", set: "Set",
    exportTitle: "Esporta la collezione", excel: "Excel (.xlsx)", csv: "CSV", json: "JSON",
    arena: "Testo per deck builder", wildcards: "Wildcard",
    notice: "Wildledger è un contenuto amatoriale non ufficiale consentito dalla Fan Content Policy. Non approvato né sostenuto da Wizards. Parte del materiale è di proprietà di Wizards of the Coast. ©Wizards of the Coast LLC. Le immagini delle carte vengono da Scryfall."
  }
};
const RARITY = ["basic", "common", "uncommon", "rare", "mythic"];
const PAGE_SIZE = 40;
const SCRYFALL_SETS = { DAR: "dom", CONF: "con" };
const CODES = { en: "English", it: "Italiano", fr: "Français", de: "Deutsch", es: "Español", pt: "Português", ja: "日本語", ko: "한국어" };

let lang = localStorage.getItem("lang") || (CODES[navigator.language.slice(0, 2)] ? navigator.language.slice(0, 2) : "en");
let tab = location.hash.slice(1) || "collection";
let summary = null;
const cache = {};

const t = (key, values = {}) => Object.entries(values).reduce(
  (text, [k, v]) => text.replace(`{${k}}`, v), (TEXT[lang] || TEXT.en)[key] ?? key);

// Text is only ever added as text nodes: deck names and files are never parsed as HTML.
function el(tag, attributes = {}, ...children) {
  const node = document.createElement(tag);
  for (const [name, value] of Object.entries(attributes)) {
    if (name.startsWith("on")) node.addEventListener(name.slice(2), value);
    else if (value !== false && value != null) node.setAttribute(name, value);
  }
  node.append(...children.flat().filter(c => c != null && c !== false));
  return node;
}

async function api(path, options) {
  const response = await fetch(`${path}?lang=${lang}`, options);
  const body = await response.json();
  if (!response.ok) throw new Error(body.error);
  return body;
}
const load = async name => cache[`${name}:${lang}`] ??= await api(`/api/${name}`);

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
  const image = el("img", { alt: box.dataset.name, onerror: () => {
    sources.shift();
    if (sources.length) queue.push(() => { image.src = sources[0]; });
    else image.remove();
  } });
  image.src = sources[0];
  box.append(image);
}

function cardFigure(card, wanted) {
  const art = el("div", { class: "art", "data-sources": JSON.stringify(imageSources(card)), "data-name": card.name },
                 el("span", {}, card.name));
  watcher.observe(art);
  const count = card.count;
  const marks = count > 4 || wanted > 4 ? [el("span", {}, `×${count}`)]
    : [0, 1, 2, 3].map(i => el("i", { class: i < count ? "on" : "" }));
  return el("figure", { class: card.rarity, title: `${card.name} (${card.set} ${card.number})` },
            art, el("figcaption", { "aria-label": `×${count}` }, marks));
}

const gem = (rarity, n) => el("span", { class: `gem ${rarity}`, title: t(rarity) }, String(n));
const costs = wildcards => el("span", { class: "cost" },
  RARITY.slice(1).filter(r => wildcards[r]).map(r => gem(r, wildcards[r])));

function select(label, options, value, onchange) {
  const node = el("select", { "aria-label": label, onchange: e => onchange(e.target.value) },
    options.map(([v, text]) => el("option", { value: v }, text)));
  node.value = value;
  return node;
}

function status() {
  if (!summary.updated) {
    return el("div", { class: "notice" }, el("p", {}, t("empty")), el("code", {}, summary.scan_command));
  }
  const date = new Date(summary.updated * 1000).toLocaleString(lang);
  return el("p", { class: "muted" }, `${t("updated", { d: date })} ${t("again")} `, el("code", {}, summary.scan_command));
}

const filters = { text: "", color: "", set: "", rarity: "", type: "", sort: "name" };

async function collectionPage() {
  const cards = await load("cards");
  let limit = PAGE_SIZE;
  const count = el("p", { class: "muted" });
  const grid = el("div", { class: "grid" });
  const more = el("button", { class: "more", onclick: () => { limit += PAGE_SIZE; draw(); } }, t("more"));
  let drawn = 0, list = [];

  function refresh() {
    const text = filters.text.toLowerCase();
    list = cards.filter(c =>
      (!text || c.name.toLowerCase().includes(text) || c.english.toLowerCase().includes(text)) &&
      (!filters.color || (filters.color === "C" ? !c.colors.length : c.colors.includes(filters.color))) &&
      (!filters.set || c.set === filters.set) && (!filters.rarity || c.rarity === filters.rarity) &&
      (!filters.type || c.types.includes(filters.type)));
    const byName = (a, b) => a.name.localeCompare(b.name, lang);
    list.sort({ name: byName, cost: (a, b) => a.cmc - b.cmc || byName(a, b),
                rarity: (a, b) => RARITY.indexOf(b.rarity) - RARITY.indexOf(a.rarity) || byName(a, b) }[filters.sort]);
    count.textContent = t("shown", { n: list.length, c: list.reduce((sum, c) => sum + c.count, 0) });
    limit = PAGE_SIZE; drawn = 0; grid.replaceChildren(); draw();
  }
  function draw() {
    grid.append(...list.slice(drawn, limit).map(c => cardFigure(c)));
    drawn = Math.min(limit, list.length);
    more.hidden = drawn >= list.length;
  }
  const set = key => value => { filters[key] = value; refresh(); };
  const colors = { W: "⚪", U: "🔵", B: "⚫", R: "🔴", G: "🟢" };
  const sets = [...new Set(cards.map(c => c.set))].sort();
  const bar = el("div", { class: "bar" },
    el("input", { type: "search", placeholder: t("search"), "aria-label": t("search"), value: filters.text,
                  oninput: e => set("text")(e.target.value) }),
    select(t("allColors"), [["", t("allColors")], ...Object.entries(colors).map(([k, v]) => [k, `${v} ${k}`]), ["C", t("colorless")]], filters.color, set("color")),
    select(t("allRarities"), [["", t("allRarities")], ...RARITY.slice(1).map(r => [r, t(r)])], filters.rarity, set("rarity")),
    select(t("allTypes"), [["", t("allTypes")], ...["creature", "instant", "sorcery", "enchantment", "artifact", "planeswalker", "land"].map(k => [k, t(k)])], filters.type, set("type")),
    select(t("allSets"), [["", t("allSets")], ...sets.map(s => [s, s])], filters.set, set("set")),
    select(t("byName"), [["name", t("byName")], ["cost", t("byCost")], ["rarity", t("byRarity")]], filters.sort, set("sort")));
  refresh();
  return [status(), bar, count, grid, more];
}

function missingTable(missing) {
  if (!missing.cards.length) return el("p", {}, t("complete"));
  return el("table", {},
    el("thead", {}, el("tr", {}, el("th", {}, t("card")), el("th", {}, t("set")),
      el("th", { class: "num" }, t("have")), el("th", { class: "num" }, t("need")))),
    el("tbody", {}, missing.cards.map(c => el("tr", {},
      el("td", {}, el("span", { class: `gem ${c.rarity}` }, c.name)), el("td", {}, `${c.set} ${c.number}`),
      el("td", { class: "num" }, String(c.have)), el("td", { class: "num" }, String(c.need))))));
}

function deckRow(deck) {
  const body = el("div");
  const row = el("details", {},
    el("summary", {},
      el("strong", {}, deck.name),
      el("span", {}, deck.colors.map(c => el("span", { class: `pip ${c}`, title: c }))),
      el("span", { class: "muted" }, `${deck.size} ${t("cards")}`),
      deck.missing.cards.length ? costs(deck.missing.wildcards) : el("span", { class: "cost muted" }, t("complete"))),
    body);
  row.addEventListener("toggle", () => {
    if (!row.open || body.childElementCount) return;
    if (deck.missing.cards.length) body.append(el("h2", {}, t("missing")), missingTable(deck.missing), el("br"));
    body.append(el("div", { class: "grid" }, deck.cards.map(c => cardFigure(c, c.count))));
  });
  return row;
}

async function decksPage() {
  const decks = await load("decks");
  const result = el("div", { "aria-live": "polite" });
  const input = el("textarea", { "aria-label": t("paste"), placeholder: "4 Exquisite Blood\n4 Vito, Thorn of the Dusk Rose" });
  const check = async () => {
    try {
      const answer = await api("/api/analyze", { method: "POST", headers: { "Content-Type": "application/json" },
                                                 body: JSON.stringify({ text: input.value }) });
      result.replaceChildren(
        el("h2", {}, `${answer.total} ${t("cards")} `, costs(answer.missing.wildcards)),
        missingTable(answer.missing),
        answer.unknown.length ? el("p", {}, `${t("unknown")} ${answer.unknown.join("; ")}`) : "");
    } catch (error) { result.replaceChildren(el("p", {}, error.message)); }
  };
  return [el("h2", {}, t("paste")), el("p", { class: "muted" }, t("pasteHint")), input,
          el("button", { onclick: check }, t("check")), result, el("br"),
          el("h2", {}, t("yourDecks")),
          decks.length ? el("div", {}, decks.map(deckRow)) : el("p", {}, t("noLog"))];
}

// The page's security policy forbids style attributes, so the width is set from code.
function meter(share) {
  const bar = el("b");
  bar.style.width = `${share}%`;
  return el("div", { class: "meter" }, bar);
}

async function setsPage() {
  const sets = await load("sets");
  return [status(), el("p", { class: "muted" }, t("completion")),
    el("table", {},
      el("thead", {}, el("tr", {}, el("th", {}, t("set")), el("th", {}),
        RARITY.slice(1).map(r => el("th", { class: "num" }, el("span", { class: `gem ${r}`, title: t(r) }))),
        el("th", { class: "num" }, "%"))),
      el("tbody", {}, sets.map(s => {
        const share = 100 * s.have / s.total;
        return el("tr", {}, el("td", {}, s.set),
          el("td", { class: "wide" }, meter(share)),
          RARITY.slice(1).map(r => el("td", { class: "num" }, s.rarities[r] ? `${s.rarities[r][0]}/${s.rarities[r][1]}` : "")),
          el("td", { class: "num" }, share.toFixed(0)));
      })))];
}

async function exportPage() {
  const link = (kind, label) => el("a", { class: "button", href: `/export/${kind}?lang=${lang}` }, label);
  return [status(), el("h2", {}, t("exportTitle")),
    el("div", { class: "bar" }, link("xlsx", t("excel")), link("csv", t("csv")), link("json", t("json")), link("txt", t("arena")))];
}

const PAGES = { collection: collectionPage, decks: decksPage, sets: setsPage, export: exportPage };
let drawing = 0;

async function render() {
  const turn = ++drawing;
  if (!PAGES[tab]) tab = "collection";
  document.documentElement.lang = lang;
  document.getElementById("tabs").replaceChildren(...Object.keys(PAGES).map(name =>
    el("button", { "aria-current": name === tab ? "page" : false, onclick: () => { location.hash = name; } }, t(name))));
  document.getElementById("notice").textContent = t("notice");
  const page = document.getElementById("page");
  page.replaceChildren(el("p", { class: "muted" }, t("loading")));
  try {
    summary ??= await api("/api/summary");
    document.getElementById("purse").replaceChildren(...RARITY.slice(1).map(r => gem(r, summary.wildcards[r])));
    const content = await PAGES[tab]();
    if (turn === drawing) page.replaceChildren(...content);
  } catch (error) {
    page.replaceChildren(el("p", {}, error.message));
  }
}

const picker = document.getElementById("lang");
picker.append(...Object.entries(CODES).map(([code, name]) => el("option", { value: code }, name)));
picker.value = lang;
picker.addEventListener("change", () => {
  lang = picker.value;
  localStorage.setItem("lang", lang);
  for (const key of Object.keys(cache)) delete cache[key];
  render();
});
addEventListener("hashchange", () => { tab = location.hash.slice(1); render(); });
render();
