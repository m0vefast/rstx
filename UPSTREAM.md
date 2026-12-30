# This fork

Glyph's copy of [rstx](https://github.com/eseifert/rstx) by Erich Seifert, under the same licences (MIT or Apache-2.0; `COPYRIGHT.md`, `LICENSE-MIT`, `LICENSE-APACHE`).

- **Stands on:** release 0.4.2, commit `f1e6933`, unchanged but for what is listed here.
- **Our branches:** `glyph` is what the app builds; work is done on `wip/...`.
- **Used by:** `acdc-fork/acdc-rst` in the Glyph repository, which takes `crates/rstx-core` by path. Nothing else here is built.

## What we changed, and why

In rstx every node that an `include` directive brings in has the directive's place as its `span()`. Glyph shows what it does not draw as its source, so it needs to know which lines of the file a node was read from, and which lines left no node at all.

| Call | What it tells |
|---|---|
| `Document::inserted()` | The texts that `include` directives inserted, in the order they were read: `path`, `written` (the text before its tabs were expanded, if that changed it), `line` and `column` (where in the file the text begins, from 1: `start-line` and `start-after` leave out what is before it), `tab_width`, `parent` (the inserted text that holds the directive) and `directive` (its place there) |
| `Document::inserted_text(index)` | One of these texts, as it was parsed |
| `Document::origin(id)` | The inserted text a node came from, and the node's place in it; `None` for a node of the document itself |
| `Document::directive_lines(text, start)` | Where each line is written of a directive between whose lines something else stands (the other cells of a table); empty for any other directive |

`Document::source()`, the tree and the messages are as before, and so is `Node::span()`, but for one thing: what ends with the blank lines of a table cell ends before them, not in the next cell.

How it works: while a document is parsed, each inserted text stands after the source in one string (`Document::text`), and spans point into it. `Document::settle_origins` then notes those places apart and puts the spans back on the directive.

Changed files, all in `crates/rstx-core/src`: `tree.rs`, `lines.rs`, `lib.rs`, `inline/mod.rs`, `block/tables.rs`, `block/directives/mod.rs`, `block/directives/tables.rs`, `block/directives/misc.rs`. Added: `crates/rstx/tests/inserted.rs`, this file, and an entry in `CHANGELOG.md`.

## Taking a new release

1. `git remote add upstream https://github.com/eseifert/rstx.git` (once), then `git fetch upstream --tags`.
2. On a `wip/...` branch, merge the release's tag.
3. Look at every place the release added that reads `Document::source()` with a span while parsing: it must read `Document::text()`. The same goes for new uses of `LineText::Source`: `LineText::is_exact()` is the question to ask.
4. Run the tests below, here and in the Glyph repository.
5. Update "Stands on" above.
6. In the Glyph repository, update the version in `acdc-fork/acdc-rst/Cargo.toml` and commit the new submodule pointer.

## Tests that must be green after

Here:

```sh
cargo test -p rstx --test inserted
cargo test -p rstx --test conformance
cargo test -p rstx-core --lib
cargo clippy -p rstx-core -p rstx --all-targets -- -D warnings
```

`inserted` reads every fixture of the corpus twice, as the document and as an included file, and compares each node's place.

In the Glyph repository, from `acdc-fork`: `cargo test -p acdc-rst`.
