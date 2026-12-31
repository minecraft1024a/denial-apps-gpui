# Example extension

See [`../docs/plugins.md`](../docs/plugins.md) for the full extension author guide
(manifest reference, localization, command actions, script protocol and the
QuickJS host API). `hello/extension.json` is a declarative extension that exercises the core widget types and
demonstrates localized text (English and Simplified Chinese) on its manifest fields.
The panel ships no pages of its own; pages come only from extensions like this
one. Third-party software adds pages by shipping a normal Arch (`.pkg.tar.zst`)
or Debian/Ubuntu (`.deb`) package that installs the manifest into
`/usr/share/denial-panel/extensions/<id>/`. Package-manager installation is the
only supported way to install extensions; the source-tree copy commands below
are only for local testing with temporary XDG directories.

## EQ presets example

`eq-presets/` is a dynamic QuickJS extension that demonstrates the multi-band
`curve`, `slider-list` and `text` widgets together with a dynamic `choice` of
presets. `main.js` renders a 10-point logarithmic EQ curve (with `showRows`
linked sliders), a 10-row slider list in one card, a preset-name text input and
a save action; saved presets live in `panel.storage` and appear in the choice
as soon as the action succeeds and the panel re-runs `describe`. It also ships
`PKGBUILD` and `debian/` recipes.

```sh
cargo build -p denial-panel --bins
tmp=$(mktemp -d)
mkdir -p "$tmp/data/denial-panel/extensions/org.example.eq-presets"
cp examples/eq-presets/extension.json examples/eq-presets/main.js \
  "$tmp/data/denial-panel/extensions/org.example.eq-presets/"
XDG_DATA_HOME="$tmp/data" XDG_CONFIG_HOME="$tmp/config" \
XDG_STATE_HOME="$tmp/state" XDG_CACHE_HOME="$tmp/cache" \
  cargo run -p denial-panel
```

`DENIAL_PANEL_JS_HELPER=/absolute/path/to/denial-panel-js` can point an
installed panel at an unbundled helper; the helper is normally found beside the
panel binary or in the system libexec paths.

## Scripted JS example

`scripted-js/` is a dynamic extension written in JavaScript and run by the
separate `denial-panel-js` QuickJS helper process. Its manifest uses
`script: { "engine": "quickjs", "entry": "main.js" }`; `main.js` defines
`panel.describe` and `panel.actions`, reads `note.txt` through
`panel.readText("note.txt")`, saves a small value with `panel.storage`, logs
through `console`, runs `/bin/echo` through `panel.run`, and uses the read-only
`panel.language` value to localize its pages and messages. It also
ships `PKGBUILD` and `debian/` recipes. To try it from a source tree, build both
binaries first and copy the extension files into a temporary user data directory:

```sh
cargo build -p denial-panel --bins
tmp=$(mktemp -d)
mkdir -p "$tmp/data/denial-panel/extensions/org.example.scripted-js"
cp examples/scripted-js/extension.json examples/scripted-js/main.js \
  examples/scripted-js/note.txt \
  "$tmp/data/denial-panel/extensions/org.example.scripted-js/"
XDG_DATA_HOME="$tmp/data" XDG_CONFIG_HOME="$tmp/config" \
XDG_STATE_HOME="$tmp/state" XDG_CACHE_HOME="$tmp/cache" \
  cargo run -p denial-panel
```

The QuickJS helper is looked up beside the `denial-panel` binary or in the
system libexec paths; set `DENIAL_PANEL_JS_HELPER=/absolute/path/to/denial-panel-js`
when running an installed `denial-panel` against an unbundled helper. The
script protocol, QuickJS host API (including `panel.storage`, `panel.getenv`,
`panel.paths`, `panel.readFile` / `panel.writeFile`, `panel.run` options and
script logging) and security limits are documented in
[`../README.md`](../README.md#脚本提供者quickjs-helper) and
[`../docs/plugins.md`](../docs/plugins.md).

## Try it from a source tree

Install the example directly into a temporary user data directory:

```sh
tmp=$(mktemp -d)
install -Dm644 examples/hello/extension.json \
  "$tmp/data/denial-panel/extensions/org.example.hello/extension.json"
XDG_DATA_HOME="$tmp/data" XDG_CONFIG_HOME="$tmp/config" \
  cargo run -p denial-panel
```

## Package it as a normal distro package

The intended way for third-party software to add pages is a regular Arch
(`.pkg.tar.zst`) or Debian/Ubuntu (`.deb`) package that installs
`extension.json` into the system extension directory:

```text
/usr/share/denial-panel/extensions/<extension-id>/extension.json
```

`denial-panel` discovers it from `$XDG_DATA_DIRS`; the distribution package
manager installs and removes it. Example recipes live in `examples/hello/`
(declarative), `examples/scripted-js/` (QuickJS) and `examples/eq-presets/`
(QuickJS curve / slider-list / text). Run the same commands from the chosen
example directory, replacing `hello` with `scripted-js` or `eq-presets`:

- Arch / pacman (`PKGBUILD`, run from the example directory):

  ```sh
  makepkg -si
  # or: makepkg && sudo pacman -U denial-panel-hello-1.0.0-1-any.pkg.tar.zst
  ```

- Debian / apt (`debian/`, run from the example directory):

  ```sh
  dpkg-buildpackage -us -uc -b
  sudo apt install ../denial-panel-hello_1.0.0_all.deb
  # eq-presets: ../denial-panel-eq-presets_1.0.0-1_all.deb
  ```

Scripted extensions only declare a dependency on `denial-panel`: the JS examples
use the `denial-panel-js` helper shipped by the panel package. Restart an
already open panel (or reopen it) to pick up a newly installed system package.

## Installation

The panel does not implement its own package installer or `--install` /
`--remove` commands. Build and install the `PKGBUILD` / `debian/` recipe with
`pacman` / `apt`; remove it with the same package manager.
