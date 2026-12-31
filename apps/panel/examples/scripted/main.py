#!/usr/bin/env python3
"""Example Denial Panel script provider.

The panel writes one JSON request to stdin and reads one JSON object from
stdout. Logs and diagnostics should go to stderr; stdout is protocol only.
The request includes `language`, the panel's current tag (for example `en`
or `zh-Hans`), so the script can localize dynamic values and messages.
"""

import json
import sys


def localized(english, chinese, language):
    return english if not str(language).startswith("zh") else chinese


def text(english, chinese):
    return {"en": english, "zh-Hans": chinese}


def describe(values, language):
    count = int(values.get("count", 0))
    mode = str(values.get("mode", "normal"))
    mode_label = localized("normal" if mode == "normal" else "loud", "正常" if mode == "normal" else "响亮", language)
    summary = localized(
        f"{count} in {mode} mode",
        f"{count}，{mode_label}模式",
        language,
    )
    return {
        "pages": [
            {
                "id": "main",
                "title": text("Scripted", "脚本扩展"),
                "description": text(
                    "Pages and live values computed by main.py.",
                    "由 main.py 计算的页面和实时值。",
                ),
                "sections": [
                    {
                        "title": text("Controls", "控件"),
                        "items": [
                            {
                                "id": "count",
                                "type": "slider",
                                "title": text("Count", "计数"),
                                "description": text(
                                    "Stored by the panel; read back by the script.",
                                    "由面板保存，脚本再读取。",
                                ),
                                "min": 0,
                                "max": 10,
                                "step": 1,
                                "default": 0,
                            },
                            {
                                "id": "mode",
                                "type": "choice",
                                "title": text("Mode", "模式"),
                                "default": "normal",
                                "options": [
                                    {
                                        "value": "normal",
                                        "label": text("Normal", "正常"),
                                    },
                                    {
                                        "value": "loud",
                                        "label": text("Loud", "响亮"),
                                    },
                                ],
                            },
                        ],
                    },
                    {
                        "title": text("Live", "实时"),
                        "items": [
                            {
                                "id": "summary",
                                "type": "info",
                                "title": text("Summary", "摘要"),
                                "description": text(
                                    "Recomputed whenever a value changes.",
                                    "值变化时重新计算。",
                                ),
                                "value": summary,
                            }
                        ],
                    },
                    {
                        "title": text("Actions", "动作"),
                        "items": [
                            {
                                "id": "bump",
                                "type": "action",
                                "title": text("Bump count", "增加计数"),
                                "description": text(
                                    "Increments count through a script handler.",
                                    "通过脚本处理函数增加计数。",
                                ),
                                "handler": "bump",
                            },
                            {
                                "id": "reset",
                                "type": "action",
                                "title": text("Reset", "重置"),
                                "handler": "reset",
                            },
                        ],
                    },
                ],
            }
        ]
    }


def main():
    try:
        request = json.load(sys.stdin)
    except Exception as error:  # noqa: BLE001
        print(json.dumps({"error": f"bad request: {error}"}))
        return
    op = request.get("op")
    language = request.get("language", "en")
    values = request.get("values") or {}
    if op == "describe":
        print(json.dumps(describe(values, language)))
    elif op == "action":
        handler = request.get("handler")
        count = int(values.get("count", 0))
        if handler == "bump":
            count = min(10, count + 1)
            print(
                json.dumps(
                    {
                        "ok": True,
                        "message": localized(
                            f"Count is now {count}",
                            f"计数现在是 {count}",
                            language,
                        ),
                        "values": {"count": count},
                    }
                )
            )
        elif handler == "reset":
            print(
                json.dumps(
                    {
                        "ok": True,
                        "message": localized("Count reset", "计数已重置", language),
                        "values": {"count": 0},
                    }
                )
            )
        else:
            print(json.dumps({"error": f"unknown handler {handler!r}"}))
    else:
        print(json.dumps({"error": f"unknown op {op!r}"}))


if __name__ == "__main__":
    main()
