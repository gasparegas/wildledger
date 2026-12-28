// node tests/test_search.js
const assert = require("node:assert");
const { matcher } = require("../wildledger/web/search.js");

const card = { name: "Sangue Squisito", english: "Exquisite Blood", text: "Whenever an opponent loses life",
  types: ["enchantment"], rarity: "rare", set: "JMP", colors: ["B"], cmc: 5, owned: 4, formats: ["historic"] };
const yes = ["", "blood", "squisito", "t:ench", "t:incant", "o:\"loses life\"", "r:r", "s:jmp", "c:b", "mv>=5", "q=4", "f:historic", "-t:creature r:rare"];
const no = ["goblin", "t:creature", "r:common", "c:wb", "mv<5", "q<4", "-c:b", "f:standard"];
for (const q of yes) assert.ok(matcher(q, { enchantment: "Incantesimo" })(card), q);
for (const q of no) assert.ok(!matcher(q)(card), q);
// English keywords work whatever language the page is in.
const local = { ...card, text: "Legame vitale", text_en: "Lifelink" };
for (const q of ["lifelink", "o:lifelink", "vitale"]) assert.ok(matcher(q)(local), q);
console.log("search ok");
