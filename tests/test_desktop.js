// What the pages keep in the desktop app: nothing may be lost without a word.
const assert = require("node:assert");
const fs = require("node:fs");
const source = fs.readFileSync(__dirname + "/../wildledger/web/app.js", "utf8");
const block = source.slice(source.indexOf("const KEPT"), source.indexOf("const browserLang"));

async function run(files, local, failing) {
  const toasts = [];
  const storage = new Map(Object.entries(local));
  const desktop = { invoke: async (command, { name, value }) => {
    if (failing === command) throw new Error("disk");
    if (command === "store_get") return files[name] ?? null;
    files[name] = value;
  } };
  const localStorage = { getItem: k => storage.get(k) ?? null, setItem: (k, v) => storage.set(k, v),
                         removeItem: k => storage.delete(k) };
  const { keep, recall } = new Function("desktop", "localStorage", "toast", "t",
    block + "return { keep, recall };")(desktop, localStorage, m => toasts.push(m), k => k);
  return { keep, recall, files, storage, toasts };
}

(async () => {
  let page = await run({ lists: "file" }, { lists: "old" });
  await page.recall();
  assert.equal(page.storage.get("lists"), "file", "the file wins");

  page = await run({}, { lists: "mine" });
  await page.recall();
  assert.equal(page.storage.get("lists"), "mine", "a missing file does not erase the copy");
  assert.equal(page.files.lists, "mine", "and is written again");

  page = await run({}, { lists: "mine" }, "store_get");
  await page.recall();
  assert.equal(page.storage.get("lists"), "mine", "an unreadable file keeps the copy");

  page = await run({}, {}, "store_set");
  page.keep("lists", "new");
  await new Promise(done => setImmediate(done));
  assert.deepEqual(page.toasts, ["errFailed"], "a failed save is said");
  console.log("desktop ok");
})().catch(error => { console.error(error.message); process.exit(1); });
