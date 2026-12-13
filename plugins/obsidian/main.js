// No service, vault scan or CLI execution. Each command acts on the active
// editor and builds its own URI from validated identifiers.
const { Plugin, Notice } = require("obsidian");

function valid(id) {
  return typeof id === "string" && /^[A-Za-z0-9_-]{1,160}$/.test(id);
}

function destination(frontmatter, review) {
  const library = frontmatter?.wisp_library;
  const paper = frontmatter?.wisp_id;
  if (!valid(library) || !valid(paper)) return null;
  return "wisp-study://open?library=" + library + "&paper=" + paper + (review ? "&obsidian=1" : "");
}

// Restrict the lookup to the quoted block under the cursor (or its own ID).
function annotation(editor, paper) {
  const n = editor.getCursor().line;
  let line = n;
  if (/^\^wisp-[a-f0-9]+$/.test(editor.getLine(line))) line -= 2;
  if (line < 0 || !editor.getLine(line).startsWith("> ")) return null;
  while (line && editor.getLine(line - 1).startsWith("> ")) line--;
  const link = editor.getLine(line).match(/\]\((wisp-study:\/\/open\?[^)]+)\)$/)?.[1];
  if (!link || !link.startsWith(paper + "&page=")) return null;
  if (!/^&page=[1-9]\d{0,6}&file=[A-Za-z0-9_-]{1,160}$/.test(link.slice(paper.length))) return null;
  while (line < editor.lineCount() && editor.getLine(line).startsWith("> ")) line++;
  if (line + 1 >= editor.lineCount()) return null;
  const id = editor.getLine(line + 1);
  return /^\^wisp-[a-f0-9]+$/.test(id) ? { link, id } : null;
}

module.exports = class WispStudy extends Plugin {
  onload() {
    const chinese = (window.localStorage.getItem("language") || navigator.language).startsWith("zh");
    const text = (en, zh) => chinese ? zh : en;
    const actions = [
      ["open-paper", text("Open paper or annotation at cursor", "打开文献或光标处标注的 PDF 页面")],
      ["copy-block", text("Copy annotation embed", "复制标注块引用")],
      ["review-sync", text("Review note sync", "打开笔记同步窗口")]
    ];
    for (const [id, name] of actions) {
      this.addCommand({
        id, name,
        editorCheckCallback: (checking, editor, ctx) => {
          if (!ctx.file) return false;
          const meta = this.app.metadataCache.getFileCache(ctx.file)?.frontmatter;
          const paper = destination(meta, id === "review-sync");
          if (!paper) return false;
          const mark = id === "review-sync" ? null : annotation(editor, paper);
          if (id === "copy-block" && !mark) return false;
          if (checking) return true;
          if (id === "copy-block") {
            const path = ctx.file.path.replace(/\.md$/i, "");
            navigator.clipboard.writeText("![[" + path + "#" + mark.id + "]]")
              .then(() => new Notice(text("Copied annotation embed", "已复制标注块引用")))
              .catch(() => new Notice(text("Unable to copy", "复制失败")));
          } else {
            window.open(mark?.link || paper);
          }
          return true;
        }
      });
    }
  }
};
