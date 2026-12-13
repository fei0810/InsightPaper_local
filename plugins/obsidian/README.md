# Wisp Study for Obsidian

This optional desktop plugin provides commands inside the Markdown editor. Exporting and syncing notes works in Wisp Study without the plugin.

## 安装

将本目录的 main.js 和 manifest.json 放进仓库的 .obsidian/plugins/wisp-study/ 下。重新加载 Obsidian 后，在「设置 → 第三方插件」中启用 Wisp Study。要求桌面版 Obsidian 1.5 或更高版本，并安装注册了 wisp-study:// 链接协议的 Wisp Study。

在 Wisp Study [导出的文献笔记](../../docs/OBSIDIAN.md)中进入编辑模式，打开命令面板，输入 Wisp Study。

- **打开文献或光标处标注的 PDF 页面**。光标位于标注引用块或块 ID 时打开相应的 PDF 页，其他位置打开该文献。
- **复制标注块引用**。在高亮、下划线或批注的引用块上执行，再粘贴到主题笔记中。
- **打开笔记同步窗口**。在 Wisp Study 里检查当前笔记的同步设置和预览，由你决定是否保存。

## Installation

Copy main.js and manifest.json to .obsidian/plugins/wisp-study/ inside the vault. Reload Obsidian and enable Wisp Study under Community plugins. Use Obsidian desktop 1.5 or later and a Wisp Study installation registered for wisp-study:// links.

From an exported paper note in editing mode, search the command palette for Wisp Study. Open the paper or annotated page at the cursor, copy an annotation embed, or review sync in Wisp Study. Review opens a dialog and never initiates a write.

The plugin uses the active editor and local note properties. It runs no shell commands, reads no account credentials and makes no network requests. Its commands can be tested locally with Node using the command below.

    node --test plugins/obsidian/test.cjs
