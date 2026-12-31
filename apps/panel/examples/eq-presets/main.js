// Example Denial Panel QuickJS extension with an equalizer curve, a slider
// list, a text field and dynamic presets saved through panel.storage.
const api = globalThis.panel;
console.log("eq-presets loaded for", api.extension, "in", api.language);

const zh = String(api.language).toLowerCase().startsWith("zh");
const tr = (english, chinese) => (zh ? chinese : english);
const text = (english, chinese) => ({ en: english, "zh-Hans": chinese });

const FREQUENCIES = [31, 62, 125, 250, 500, 1000, 2000, 4000, 8000, 16000];
const BAND_IDS = [
  "b31",
  "b62",
  "b125",
  "b250",
  "b500",
  "b1k",
  "b2k",
  "b4k",
  "b8k",
  "b16k",
];
const BAND_LABELS = [
  "31 Hz",
  "62 Hz",
  "125 Hz",
  "250 Hz",
  "500 Hz",
  "1 kHz",
  "2 kHz",
  "4 kHz",
  "8 kHz",
  "16 kHz",
];
const BUILT_IN = {
  flat: FREQUENCIES.map(() => 0),
  warm: [-2, -1, 0, 1, 2, 2, 1, 0, -1, -2],
  bright: [1, 1, 1, 1, 1, 1, 2, 2, 2, 2],
};
const MAX_SAVED = 3;

function savedPresets() {
  const raw = api.storage.get("presets");
  if (!raw || typeof raw !== "object" || Array.isArray(raw)) {
    return {};
  }
  return raw;
}

function presetNames() {
  const saved = savedPresets();
  const names = Object.keys(BUILT_IN).concat(
    Object.keys(saved).filter((name) => !(name in BUILT_IN))
  );
  // The choice widget accepts 2..6 options; keep built-ins plus the newest
  // saved presets within that limit.
  return names.slice(0, 3 + MAX_SAVED);
}

function numberList(values, fallback) {
  if (!Array.isArray(values) || values.length !== fallback.length) {
    return fallback.slice();
  }
  return values.map((value, index) => {
    const number = Number(value);
    return Number.isFinite(number) ? Math.min(12, Math.max(-12, number)) : fallback[index];
  });
}

function bandObject(values) {
  const result = {};
  const source =
    values && typeof values === "object" && !Array.isArray(values) ? values : {};
  for (const id of BAND_IDS) {
    const number = Number(source[id]);
    result[id] = Number.isFinite(number) ? Math.min(12, Math.max(-12, number)) : 0;
  }
  return result;
}

function describe(values) {
  const names = presetNames();
  const requested = String(values.preset ?? "flat");
  const selected = names.includes(requested) ? requested : "flat";
  const saved = savedPresets();
  const savedCount = Object.keys(saved).length;
  const curve = numberList(values.eqCurve, BUILT_IN.flat);
  const bands = bandObject(values.eqBands);

  return {
    pages: [
      {
        id: "main",
        title: text("EQ Presets", "均衡器预设"),
        description: text(
          "Drag the 10-point curve or the 10-row slider list, name a preset and save it.",
          "拖动 10 点曲线或 10 行滑条列表，输入名称并保存为预设。"
        ),
        sections: [
          {
            title: text("Presets", "预设"),
            items: [
              {
                id: "preset",
                type: "choice",
                title: text("Preset", "预设"),
                description: text(
                  "Saved presets appear here after the save action.",
                  "保存动作完成后，新预设会立即出现在这里。"
                ),
                default: selected,
                options: names.map((name) => ({
                  value: name,
                  label:
                    name in BUILT_IN
                      ? name
                      : tr(`Saved: ${name}`, `已保存：${name}`),
                })),
              },
              {
                id: "profileName",
                type: "text",
                title: text("Preset name", "预设名称"),
                description: text(
                  "Typed into the shared text input; committed on Enter or blur.",
                  "通过共享文本输入框输入，回车或失焦时提交。"
                ),
                placeholder: text("New preset name", "新预设名称"),
                maxLength: 48,
                default: "",
              },
              {
                id: "save",
                type: "action",
                title: text("Save preset", "保存预设"),
                description: text(
                  "Stores the curve and slider list in panel.storage.",
                  "把曲线和滑条列表保存到 panel.storage。"
                ),
                handler: "save",
              },
              {
                id: "saved",
                type: "info",
                title: text("Saved presets", "已保存预设"),
                value: tr(`${savedCount} saved`, `已保存 ${savedCount} 个`),
              },
            ],
          },
          {
            title: text("10-band curve", "10 段曲线"),
            items: [
              {
                id: "eqCurve",
                type: "curve",
                title: text("EQ curve", "EQ 曲线"),
                description: text(
                  "10 frequency points on a logarithmic x axis; drag up and down to adjust.",
                  "对数横轴上的 10 个频点；上下拖动调整增益。"
                ),
                min: -12,
                max: 12,
                step: 1,
                unit: "dB",
                showRows: true,
                points: FREQUENCIES.map((x, index) => ({
                  id: BAND_IDS[index],
                  label: BAND_LABELS[index],
                  x,
                })),
                default: BUILT_IN.flat,
              },
            ],
          },
          {
            title: text("Slider list", "滑条列表"),
            items: [
              {
                id: "eqBands",
                type: "slider-list",
                title: text("EQ bands", "EQ 频段"),
                description: text(
                  "All 10 bands share one card; the value is an object keyed by row id.",
                  "10 个频段位于同一张卡片；值是按行 id 索引的对象。"
                ),
                rows: BAND_IDS.map((id, index) => ({
                  id,
                  title: BAND_LABELS[index],
                  min: -12,
                  max: 12,
                  step: 1,
                  unit: "dB",
                  default: 0,
                })),
              },
            ],
          },
        ],
      },
    ],
  };
}

api.describe = (values) => describe(values);

api.actions.save = (values) => {
  const name = String(values.profileName ?? "").trim().slice(0, 48);
  if (!name) {
    throw new Error(tr("Enter a preset name first", "请先输入预设名称"));
  }
  const curve = numberList(values.eqCurve, BUILT_IN.flat);
  const bands = bandObject(values.eqBands);
  const saved = savedPresets();
  saved[name] = { curve, bands };
  const keys = Object.keys(saved);
  while (keys.length > MAX_SAVED) {
    delete saved[keys.shift()];
  }
  api.storage.set("presets", saved);
  console.log("saved preset", name, curve, bands);
  return {
    ok: true,
    message: tr(`Saved preset "${name}"`, `已保存预设“${name}”`),
  };
};
