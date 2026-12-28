// The version shown, and when to say that a newer one is out.
const assert = require("node:assert");
const fs = require("node:fs");
const source = fs.readFileSync(__dirname + "/../wildledger/web/app.js", "utf8");
const block = source.slice(source.indexOf("const VERSION"), source.indexOf("/* end of version */"));
const { VERSION, newer } = new Function(block + "return { VERSION, newer };")();

const built = /^version = "([^"]+)"/m.exec(fs.readFileSync(__dirname + "/../desktop/Cargo.toml", "utf8"))[1];
assert.equal(VERSION, built, "the pages show the version the app is built as");

assert.ok(newer("v0.2.0", "0.1.0"));
assert.ok(newer("0.1.10", "0.1.9"), "numbers, not text");
assert.ok(newer("v1.0.0", "0.9.9"));
for (const tag of ["v0.1.0", "v0.0.9", "", "latest", "v2", "v1.0.0-beta", "<b>9.9.9</b>", undefined])
  assert.equal(newer(tag, "0.1.0"), false, String(tag));
console.log("update ok");
