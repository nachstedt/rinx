# The specification's examples

`commonmark-0.31.2.json` is <https://spec.commonmark.org/0.31.2/spec.json>,
unchanged: the examples of the CommonMark specification, by John MacFarlane,
under [CC-BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/).

`blocks.txt` is a modified version of these examples, itself under CC-BY-SA 4.0:
their text, taken apart into blocks. Being under that licence, this directory is
left out of the published crate.

`blocks.txt` holds the blocks markdown-it-py 4.4.0 reads in each: the kind, the
lines and the text of each block, indented below the block around it. `text` is
a paragraph of a tight list. A link definition has its label, destination and
title. Save the script below outside the repository to generate it again:

```bash
uv run --no-project --with markdown-it-py==4.4.0 python outline.py \
    commonmark-0.31.2.json > blocks.txt
```

```python
"""Prints the blocks markdown-it-py reads, in the form tests/outline/mod.rs has."""

import json

from markdown_it import MarkdownIt

KINDS = {"code_block": "code", "html_block": "html"}


def outline(text, max_nesting=1000):
    md = MarkdownIt("commonmark", {"maxNesting": max_nesting})
    md.core.ruler.enableOnly(["normalize", "block"])
    # Definitions are compared with their destination as written.
    md.normalizeLink = str.strip
    env = {}
    lines = []
    paragraph = ""
    depth = 0

    def add(kind, token, content=None):
        first, end = token.map
        shown = "" if content is None else " " + json.dumps(content, ensure_ascii=False)
        lines.append(f"{' ' * depth}{kind} {first}-{end}{shown}")

    tokens = md.parse(text, env)
    for index, token in enumerate(tokens):
        kind = token.type
        content = token.content.removesuffix("\n")
        if kind == "paragraph_open":
            paragraph = "text" if token.hidden else "paragraph"
        elif kind == "heading_open":
            add("heading" + token.tag[1:], token, tokens[index + 1].content)
        elif kind == "inline" and paragraph:
            add(paragraph, token, content)
            paragraph = ""
        elif kind == "hr":
            add("hr", token)
        elif kind in KINDS:
            add(KINDS[kind], token, content)
        elif kind == "fence":
            add(f"fence {json.dumps(token.markup + token.info, ensure_ascii=False)}", token, content)
        elif kind == "blockquote_open":
            add("quote", token)
            depth += 1
        elif kind in ("bullet_list_open", "ordered_list_open"):
            start = "" if kind[0] == "b" else token.attrs.get("start", 1)
            add(f"list {start}{token.markup}", token)
            depth += 1
        elif kind == "list_item_open":
            add(f"item {token.info}{token.markup}", token)
            depth += 1
        elif kind.endswith("_close") and token.type not in ("paragraph_close", "heading_close"):
            depth -= 1
    definitions = [{"label": k, **v} for k, v in env.get("references", {}).items()]
    definitions += env.get("duplicate_refs", [])
    for found in sorted(definitions, key=lambda found: found["map"]):
        first, end = found["map"]
        parts = [found["label"], found["href"], found["title"]]
        shown = " ".join(json.dumps(part, ensure_ascii=False) for part in parts)
        lines.append(f"definition {first}-{end} {shown}")
    return lines


if __name__ == "__main__":
    import sys
    from pathlib import Path

    for example in json.loads(Path(sys.argv[1]).read_text(encoding="utf-8")):
        print(f"=== {example['example']}")
        for line in outline(example["markdown"]):
            print(line)
```
