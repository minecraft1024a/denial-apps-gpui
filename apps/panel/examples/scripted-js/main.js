// Example Denial Panel QuickJS script provider.
//
// The panel sends one JSON request and expects one JSON result. The only host
// capabilities are the explicit `panel` API documented in apps/panel/README.md:
// logging, readText (extension-local files), storage, run (an absolute
// program, no shell), and the read-only extension, extensionDir, language,
// paths and getenv values.
const api = globalThis.panel;
console.log("scripted-js loaded for", api.extension, "in", api.language);

const zh = String(api.language).toLowerCase().startsWith("zh");
const tr = (english, chinese) => (zh ? chinese : english);
const text = (english, chinese) => ({ en: english, "zh-Hans": chinese });

function describe(values) {
  const count = Math.min(10, Math.max(0, Number(values.count ?? 0)));
  const mode = String(values.mode ?? "normal");
  const modeLabel = mode === "normal" ? tr("normal", "正常") : tr("loud", "响亮");
  const savedCount = api.storage.get("lastCount");
  let note;
  try {
    note = api.readText("note.txt").trim();
  } catch (error) {
    note = tr("note unavailable: ", "无法读取说明：") + error.message;
  }
  return {
    pages: [
      {
        id: "main",
        title: text("Scripted JS", "JS 脚本扩展"),
        description: text(
          "Pages and live values computed by main.js in QuickJS.",
          "由 QuickJS 中的 main.js 计算的页面和实时值。"
        ),
        sections: [
          {
            title: text("Controls", "控件"),
            items: [
              {
                id: "count",
                type: "slider",
                title: text("Count", "计数"),
                description: text(
                  "Stored by the panel; read back by the script.",
                  "由面板保存，脚本再读取。"
                ),
                min: 0,
                max: 10,
                step: 1,
                default: 0,
              },
              {
                id: "mode",
                type: "choice",
                title: text("Mode", "模式"),
                default: "normal",
                options: [
                  { value: "normal", label: text("Normal", "正常") },
                  { value: "loud", label: text("Loud", "响亮") },
                ],
              },
            ],
          },
          {
            title: text("Live", "实时"),
            items: [
              {
                id: "summary",
                type: "info",
                title: text("Summary", "摘要"),
                description: text(
                  "Recomputed whenever a value changes.",
                  "值变化时重新计算。"
                ),
                value: tr(`${count} in ${mode} mode`, `${count}，${modeLabel}模式`),
              },
              {
                id: "note",
                type: "info",
                title: text("Bundled note", "随包说明"),
                description: text(
                  "Read with panel.readText(\"note.txt\").",
                  "通过 panel.readText(\"note.txt\") 读取。"
                ),
                value: note,
              },
              {
                id: "saved",
                type: "info",
                title: text("Saved count", "已保存计数"),
                description: text(
                  "Kept per extension with panel.storage.",
                  "通过 panel.storage 按扩展保存。"
                ),
                value:
                  savedCount === undefined
                    ? tr("none", "无")
                    : String(savedCount),
              },
            ],
          },
          {
            title: text("Actions", "动作"),
            items: [
              {
                id: "bump",
                type: "action",
                title: text("Bump count", "增加计数"),
                description: text(
                  "Increments count through a script handler.",
                  "通过脚本处理函数增加计数。"
                ),
                handler: "bump",
              },
              {
                id: "reset",
                type: "action",
                title: text("Reset", "重置"),
                handler: "reset",
              },
              {
                id: "echo",
                type: "action",
                title: text("Run echo", "运行 echo"),
                description: text(
                  "Calls panel.run(\"/bin/echo\", ...) directly, without a shell.",
                  "直接调用 panel.run(\"/bin/echo\", ...)，不经过 shell。"
                ),
                handler: "echo",
              },
            ],
          },
        ],
      },
    ],
  };
}

api.describe = (values) => describe(values);

api.actions.bump = (values) => {
  const count = Math.min(10, Math.max(0, Number(values.count ?? 0)) + 1);
  api.storage.set("lastCount", count);
  console.log("bumped count to", count);
  return {
    ok: true,
    message: tr(`Count is now ${count}`, `计数现在是 ${count}`),
    values: { count },
  };
};

api.actions.reset = () => {
  api.storage.delete("lastCount");
  return {
    ok: true,
    message: tr("Count reset", "计数已重置"),
    values: { count: 0 },
  };
};

api.actions.echo = () => {
  const result = api.run("/bin/echo", ["hello", "from", "panel.run"]);
  if (!result.success) {
    throw new Error(`echo failed with code ${result.code}`);
  }
  api.log("echo action completed");
  return { ok: true, message: result.stdout.trim() };
};
