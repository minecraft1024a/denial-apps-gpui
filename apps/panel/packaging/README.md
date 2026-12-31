# Packaging notes

For extension author documentation, including manifest reference, script protocol
and packaging recipes, see [`../docs/plugins.md`](../docs/plugins.md).

A distribution package for Denial Panel should install both binaries and the
desktop/AppStream files:

```text
/usr/bin/denial-panel
/usr/libexec/denial-panel/denial-panel-js
/usr/share/applications/org.denialwm.Panel.desktop
/usr/share/metainfo/org.denialwm.Panel.metainfo.xml
/usr/share/icons/hicolor/scalable/apps/org.denialwm.Panel.svg
```

`denial-panel-js` is the separate QuickJS helper process used only by extensions
whose manifest declares `script: { "engine": "quickjs", "entry": "..." }`.
`denial-panel` never links QuickJS into its own process. It looks for the helper
in this order: `DENIAL_PANEL_JS_HELPER` (must be an absolute path), beside the
panel executable, one directory above it, `/usr/libexec/denial-panel/`,
`/usr/lib/denial-panel/`, and `/usr/bin/`. Installing it to
`/usr/libexec/denial-panel/denial-panel-js` is recommended; keeping it beside
`/usr/bin/denial-panel` also works.

Extension packages (for example `examples/hello/`, `examples/scripted/` and
`examples/scripted-js/`) depend on `denial-panel` and install their files under
`/usr/share/denial-panel/extensions/<extension-id>/`. They are installed and
removed only by the distribution package manager (pacman / apt); the panel has
no built-in installer or `--install` / `--remove` command. They do not need to
ship the helper themselves.
