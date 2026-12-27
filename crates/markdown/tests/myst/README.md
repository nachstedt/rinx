# The syntax of MyST

`tables.md`, `alerts.md`, `strikethrough.md`, `strikethrough_single_tilde.md`,
`tasklists.md`, `smartquotes.md`, `typographer.md`, `linkify.md` and
`disable_code_block.md` are from
[markdown-it-py](https://github.com/executablebooks/markdown-it-py) 4.4.0
(`tests/test_port/fixtures/`), `myst_block.md`, `myst_role.md`,
`amsmath.md`, `colon_fence.md`, `deflist.md`, `dollar_math.md`,
`gfm_autolink.md`, `substitution.md` and `attrs.md` are from
[mdit-py-plugins](https://github.com/executablebooks/mdit-py-plugins) 0.8.0
(`tests/fixtures/`), all unchanged, but for the settings in the titles of
`disable_code_block.md`, the titles of the first cases of `strikethrough.md` and
`typographer.md` and the HTML of "display equation with blank lines" in `dollar_math.md`, which
MyST-Parser allows and the tests of the plugin do not,
and under the MIT licence, but for the cases of `tables.md` that are from the
GFM specification: these are under CC-BY-SA 4.0 (`THIRD_PARTY.md`).
Each case is a title, a text and its HTML, with a `.` on the lines around and
between the last two.

`cases.md` has the same form, with an outline in place of the HTML: what the
parser that MyST-Parser 5.2.1 makes with its default settings
(`create_md_parser`) reads in the text. The blocks are written as in
`../spec/blocks.txt`. The line below a text starts with `=` and has the markup
in it. The texts under "Footnotes of the plugin" and "Front matter of the
plugin" are from mdit-py-plugins as well (`footnote.md`, `front_matter.md`);
the others were written for rinx.

`options.md` is the same with other settings, which its titles end with:
`(+deflist -code)` turns an extension on and a rule off, `-dmath_allow_space`
and `-linkify_fuzzy_links` a setting.

The HTML of `tasklists.md` is compared with what the test writes from the blocks,
not with the page rinx renders. That page differs: the text of a task's first
paragraph names its box (`aria-labelledby`, and a `<span>` around the text).

After adding a case, with anything for its outline, save the script below
outside the repository to write all outlines again:

```bash
uv run --no-project --with myst-parser==5.2.1 --with markdown-it-py==4.4.0 \
    --with mdit-py-plugins==0.8.0 python outline.py cases.md   # or options.md
```

```python
"""Writes what MyST-Parser reads, in the form tests/outline/mod.rs has."""

import json
import re
import sys
from pathlib import Path

from markdown_it.renderer import RendererHTML
from myst_parser.config.main import MdParserConfig
from myst_parser.parsers.mdit import create_md_parser

BLOCKS = {
    "code_block": "code",
    "front_matter": "front_matter",
    "html_block": "html",
    "myst_line_comment": "comment",
}
EXTENSIONS = {"colon_fence", "deflist", "tasklist", "strikethrough", "alert", "dollarmath", "amsmath",
              "replacements", "smartquotes", "linkify", "gfm_autolink", "substitution",
              "attrs_inline", "attrs_image", "attrs_block"}
# Those that a plugin gives its own tokens.
OWN_CLASSES = {"markdown-alert", "myst-block", "myst-line-comment", "myst-target", "substitution",
               "contains-task-list", "task-list-item"}
NAMES = {"myst_block_break": "break", "myst_target": "target"}


def quoted(text):
    return json.dumps(text, ensure_ascii=False)


def attributes(token):
    """Those that braces give `token`, but not the ones it has by itself."""
    own = {"href", "src", "alt", "title", "start", "style", "text"}
    found = {key: value for key, value in sorted(token.attrs.items()) if key not in own}
    names = found.get("class", "").split(" ")
    names = [name for name in names if name not in OWN_CLASSES and not name.startswith("markdown-alert-")]
    found["class"] = " ".join(names)
    found = {key: value for key, value in found.items() if key != "class" or value}
    return " " + json.dumps(found, ensure_ascii=False, separators=(",", ":")) if found else ""


def markup(tokens):
    """The markup in the children of an inline token."""
    pieces = []
    text = ""
    tokens = iter(tokens or [])
    for token in tokens:
        kind = token.type
        if kind == "text" or (kind == "text_special" and token.content == token.markup):
            # Without the rule "newline", the spaces around one are kept.
            text += re.sub(" *\n[ \t]*", "\n", token.content)
            continue
        if kind == "text_special":
            name = "escaped" if token.info == "escape" else "entity"
            piece = f"{name} {quoted(token.content)}"
        elif kind == "code_inline":
            piece = f"{token.markup} {quoted(token.content)}{attributes(token)}"
        elif kind.startswith("math_inline"):
            piece = f"{token.markup} {quoted(token.content)}"
        elif kind == "substitution_inline":
            piece = f"substitution {quoted(token.content)}"
        elif kind == "myst_role":
            piece = f"role {token.meta['name']} {quoted(token.content)}"
        elif kind == "footnote_ref":
            piece = f"footnote {quoted(token.meta['label'])}"
        elif kind == "html_inline":
            piece = f"html {quoted(token.content)}"
        elif kind == "link_open" and token.info == "auto":
            piece = f"autolink {quoted(token.attrs['href'])} {quoted(next(tokens).content)}{attributes(token)}"
            next(tokens)
        elif kind == "link_open":
            title = token.attrs.get("title", "")
            piece = f"link {quoted(token.attrs['href'])} {quoted(title)}{attributes(token)}("
        elif kind == "image":
            title = token.attrs.get("title", "")
            piece = f"image {quoted(token.attrs['src'])} {quoted(title)}{attributes(token)}( {markup(token.children)} )"
        elif kind.endswith("_open"):
            piece = f"{token.tag}{attributes(token)}("
        else:
            piece = ")" if kind.endswith("_close") else kind.removesuffix("break")
        if text:
            pieces.append(quoted(text))
            text = ""
        pieces.append(piece)
    if text:
        pieces.append(quoted(text))
    return " ".join(pieces)


def config(title):
    """The settings that `title` ends with: `(+table -code)` for example."""
    settings = {"disable_syntax": [], "enable_extensions": set()}
    if title.endswith(")"):
        for change in title[:-1].rsplit("(", 1)[-1].split():
            if change.startswith(("-dmath_", "-linkify_")):
                settings[change[1:]] = False
            elif change[0] == "-":
                settings["disable_syntax"].append(change[1:])
            elif change[1:] in EXTENSIONS:
                settings["enable_extensions"].add(change[1:])
            elif change[0] == "+":
                settings[change[1:]] = True
    return MdParserConfig(**settings)


def outline(text, title="", max_nesting=1000):
    md = create_md_parser(config(title), RendererHTML)
    md.options["maxNesting"] = max_nesting
    # Which text was written with an escape or entity shows only before this.
    md.core.ruler.disable("text_join")
    env = {}
    lines = []
    texts = ""
    given = ""
    title = False
    depth = 0

    def add(kind, token, content=None):
        first, end = token.map
        shown = ("" if content is None else " " + quoted(content)) + (given or attributes(token))
        lines.append(f"{' ' * depth}{kind} {first}-{end}{shown}")

    tokens = md.parse(text, env)
    for index, token in enumerate(tokens):
        kind = token.type
        content = token.content.removesuffix("\n")
        if kind == "paragraph_open":
            texts = "text" if token.hidden else "paragraph"
            given = attributes(token)
        elif kind == "heading_open":
            texts = "heading" + token.tag[1:]
            given = attributes(token)
            # An underlined heading has its underline among its lines.
            tokens[index + 1].map = token.map
        elif kind in ("th_open", "td_open"):
            align = token.attrs.get("style", "").removeprefix("text-align:")
            texts = f"cell {align}".rstrip()
        elif kind == "dt_open":
            texts = "term"
        elif kind == "dl_open":
            add("definitions", token)
            depth += 1
        elif kind == "dd_open":
            # Its first line may be that of the term.
            lines.append(f"{' ' * depth}definition -{token.map[1]}")
            depth += 1
        elif kind == "inline" and title:
            pass
        elif kind == "inline":
            if texts == "term":
                lines.append(f"{' ' * depth}term {token.map[0]} {quoted(token.content)}")
            else:
                add(texts, token, token.content)
                given = ""
            lines.append(f"{' ' * depth}= {markup(token.children)}".rstrip())
        elif kind == "hr":
            add("hr", token)
        elif kind in BLOCKS:
            add(BLOCKS[kind], token, content if kind == "code_block" or kind == "html_block" else token.content)
        elif kind in NAMES:
            add(f"{NAMES[kind]} {quoted(token.content)}", token)
        elif kind == "amsmath":
            numbered = "" if token.meta["numbered"] else " numbered"
            add(f"amsmath{numbered}", token, token.content)
        elif kind == "substitution_block":
            add(f"substitution {quoted(token.content)}", token)
        elif kind == "math_block":
            add("math", token, token.content)
        elif kind == "math_block_label":
            add(f"math {quoted(token.info)}", token, token.content)
        elif kind in ("fence", "colon_fence"):
            add(f"fence {quoted(token.markup + token.info)}", token, content)
        elif kind == "table_open":
            add("table", token)
            depth += 1
        elif kind == "tr_open":
            add("row", token)
            depth += 1
        elif kind == "blockquote_open":
            add("quote", token)
            depth += 1
        elif kind == "alert_open":
            add(f"alert {token.info.lower()}", token)
            depth += 1
        elif kind in ("alert_title_open", "alert_title_close"):
            title = kind.endswith("open")
        elif kind == "footnote_reference_open":
            add(f"footnote {quoted(token.meta['label'])}", token)
            depth += 1
        elif kind in ("bullet_list_open", "ordered_list_open"):
            start = "" if kind[0] == "b" else token.attrs.get("start", 1)
            add(f"list {start}{token.markup}", token)
            depth += 1
        elif kind == "list_item_open":
            task = {None: "", True: " [x]", False: " [ ]"}[token.meta.get("checked")]
            add(f"item {token.info}{token.markup}{task}", token)
            depth += 1
        elif kind in ("thead_open", "tbody_open", "thead_close", "tbody_close"):
            pass
        elif kind in ("paragraph_close", "heading_close", "th_close", "td_close", "dt_close"):
            pass
        elif kind.endswith("_close"):
            depth -= 1
        else:
            raise ValueError(kind)
    definitions = [{"label": k, **v} for k, v in env.get("references", {}).items()]
    definitions += env.get("duplicate_refs", [])
    for found in sorted(definitions, key=lambda found: found["map"]):
        first, end = found["map"]
        parts = [found["label"], found["href"], found["title"]]
        lines.append(f"definition {first}-{end} " + " ".join(map(quoted, parts)))
    return lines


if __name__ == "__main__":
    path = Path(sys.argv[1])
    parts = path.read_text(encoding="utf-8").split("\n.\n")
    for at in range(0, len(parts) - 1, 3):
        title = parts[at].strip()
        parts[at + 2] = "\n".join(outline(parts[at + 1] + "\n", title))
    path.write_text("\n.\n".join(parts), encoding="utf-8")
```
