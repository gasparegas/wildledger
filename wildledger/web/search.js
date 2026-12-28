"use strict";
// Search like deck builders do: plain words, or t:creature o:draw r:rare c:wu s:fdn mv<=2 q<4.
// A leading "-" excludes. Every part must match.
const SEARCH_PART = /(-?)(?:([a-z]+)(<=|>=|[:=<>]))?(?:"([^"]*)"|(\S+))/gi;
const RARITY_LETTERS = { c: "common", u: "uncommon", r: "rare", m: "mythic" };

const compare = (have, operator, want) => ({ "<": have < want, ">": have > want, "<=": have <= want,
  ">=": have >= want, "=": have === want, ":": have === want })[operator];

function matcher(query, typeNames = {}) {
  const parts = [...query.toLowerCase().matchAll(SEARCH_PART)].map(([, minus, key, operator, quoted, word]) => {
    const value = quoted ?? word;
    const has = text => (text || "").toLowerCase().includes(value);
    let test;
    if (key === "t") test = c => c.types.some(k => k.startsWith(value) || (typeNames[k] || "").toLowerCase().startsWith(value));
    else if (key === "o") test = c => has(c.text) || has(c.text_en);
    else if (key === "r") test = c => c.rarity === (RARITY_LETTERS[value] || value);
    else if (key === "s" || key === "e") test = c => c.set.toLowerCase() === value;
    else if (key === "f") test = c => (c.formats || []).includes(value);
    else if (key === "c") test = c => value === "c" ? !c.colors.length
      : [...value.toUpperCase()].every(x => c.colors.includes(x));
    else if (key === "mv") test = c => compare(c.cmc, operator, Number(value));
    else if (key === "q") test = c => compare(c.owned, operator, Number(value));
    else {
      const text = key ? `${key}${operator}${value}` : value;
      test = c => [c.name, c.english, c.text, c.text_en].some(s => (s || "").toLowerCase().includes(text));
    }
    return minus ? c => !test(c) : test;
  });
  return card => parts.every(test => test(card));
}
if (typeof module !== "undefined") module.exports = { matcher };
