const test = require("node:test");
const assert = require("node:assert/strict");
const fs = require("node:fs");
const vm = require("node:vm");
const path = require("node:path");

function instance() {
  const commands = {};
  const opened = [], copies = [];
  const module = {};
  const meta = { wisp_library: "L-123", wisp_id: "P-456" };
  class Plugin {
    app = { metadataCache: { getFileCache: () => ({ frontmatter: meta }) } };
    addCommand(command) { commands[command.id] = command.editorCheckCallback; }
  }
  vm.runInNewContext(fs.readFileSync(path.join(__dirname, "main.js"), "utf8"), {
    module, require: () => ({ Plugin, Notice: class {} }),
    window: { open: link => opened.push(link), localStorage: { getItem: () => "zh" } },
    navigator: { clipboard: { writeText: async text => copies.push(text) } },
  });
  new module.exports().onload();
  const url = "wisp-study://open?library=L-123&paper=P-456";
  const lines = ["> [p.2](" + url + "&page=2&file=R-5)", "> ", "> Quote", "", "^wisp-abc123", "", "Thoughts"];
  const call = (name, line, check = false) => commands[name](check, {
    getCursor: () => ({ line }), getLine: n => lines[n], lineCount: () => lines.length
  }, { file: { path: "Literature/试验.md" } });
  return { call, copies, opened, meta, lines, url };
}

test("Commands are inert until invoked, and choose the annotated resource", () => {
  const { call, copies, opened, url } = instance();
  assert.ok(call("open-paper", 2, true));
  assert.equal(opened.length, 0);
  call("open-paper", 2);
  call("open-paper", 6);
  call("review-sync", 4);
  assert.deepEqual(opened, [url + "&page=2&file=R-5", url, url + "&obsidian=1"]);
  assert.ok(call("copy-block", 4));
  assert.deepEqual(copies, ["![[Literature/试验#^wisp-abc123]]"]);
  assert.equal(call("copy-block", 6), false);
});

test("Do not follow arbitrary links or commands in Markdown", () => {
  const { call, opened, lines, meta, url } = instance();
  lines[0] = "> [page](https://invalid.example)";
  call("open-paper", 2);
  assert.deepEqual(opened, [url]);
  meta.wisp_id = "P-123&obsidian=1";
  assert.equal(call("open-paper", 2), false);
  assert.equal(call("review-sync", 0), false);
  assert.equal(opened.length, 1);
});
