# 53. Site search: a symbol index of our own, and Pagefind for full text

## Status

Accepted.

## Context

Sphinx sites have a search page and rinx sites have none, which anyone
migrating notices at once. Readers of API documentation search in two ways:
they type a name (`lru_cache`, `Popen`) and want its definition, or they type
words (`logging to file`) and want the page explaining them.

The numbers below come from CPython's documentation as rinx renders it (526
pages, 58 MB of HTML), searched in headless Chrome. The queries and their
expected pages are in `scripts/search_queries.json`: 14 names and 8 prose
queries known while this was designed, and 23 written down later as a check
against overfitting. "First" means the right page is the first row, "top five"
that it is among the first five.

What Sphinx does sets the scale. Its `searchindex.js` for CPython is one file
of 3.7 MB (0.85 MB gzipped), which a browser loads whole before the first
answer. It works from `file://`, since a `<script>` may be loaded there.

## Decision

### 1. Two searches in one list

- **Names and titles** come from `search_symbols.js`, an index rinx writes
  itself (§3). A classic `<script>` loads it, so it works from `file://`.
- **Full text** comes from [Pagefind](https://pagefind.app) 1.6, a prebuilt,
  checksummed binary run as a build tool, the way PlantUML is (ADR 012). It
  needs a web server, because browsers refuse `fetch` and ES modules on
  `file://`. There the dialog says that only names and titles are searched.

Search is on by default, and `search = False` on `rinx_site` turns it off.

Pagefind alone ranks names poorly: `getattr` and `dumps` don't reach the top
five. The one other setting of its ranking options tried lifted the names in
the top five to 13 but lowered those first to 7. A list of names, in turn,
cannot answer prose. Together:

| | names, first | names, top five | prose, first | prose, top five |
|---|---|---|---|---|
| Pagefind on the plain pages | 8/14 | 11/14 | 5/8 | 8/8 |
| Pagefind with §4's attributes | 11/14 | 12/14 | 3/8 | 8/8 |
| **symbols, then Pagefind with §4's attributes** | **14/14** | **14/14** | **4/8** | **8/8** |

`dumps` is also `marshal.dumps` and `pickle.dumps`. Accepting those pages too
gives the first two rows one more name in the top five and changes nothing
else.

The queries written down later, for the combined search:

| | first | top five |
|---|---|---|
| names (4 before anything ran, 4 before the revision below) | 7/8 | 8/8 |
| prose (4 and 5) | 7/9 | 8/9 |
| a name with further words (6, before the revision) | 5/6 | 6/6 |

The one query missing from the top five is `catching exceptions`, whose
tutorial page says "handling". `Counter` finds `typing.Counter` before
`collections.Counter`: both match equally well and the shorter name wins.

The order of the match classes was revised once, after a first run gave 13/14:
the heading "popen" in a release note stood above `subprocess.Popen`. A heading
that is a name mentions the object, and the object's own entry defines it, so a
name typed in its own case now precedes a title. The queries marked as written
before the revision were chosen knowing of that failure, but not run before.

### 2. How names are matched, and which stand above full text

The query is trimmed; enclosing quotes, a leading `@` or `~`, and a trailing `(`
or `()` are dropped, except after the word `operator`: `Foo::operator()` is a
name. A name's *components* are separated by `.`, `::` or whitespace, in the
query too, so `path join` asks for `os.path.join`. A title's *words* are its
runs of letters, digits, combining marks and `_`, compared without case.

A query about symbols is compared with titles **literally**: its text, but for
case and the width of whitespace, must be the title (class 3 or 6), start it (6)
or be inside it (8), and class 7 doesn't apply. By words, `C++` would be `c` and
match every title with a word in "c", and `:=` would be nothing. A query is
literal if it has no word at all (`**`, `...`), or a symbol that is not directly
between two word characters. Symbols are all characters but those of words,
whitespace, `.`, `::`, commas, quotes, and a dash standing alone. So `C++`,
`->`, `a & b` and `--no-cache` are literal; `input/output`, `lru-cache` and
`json — JSON encoder` are not. Names are matched the same way in either case.

| Class | The query is | Example | |
|---|---|---|---|
| 0 | the full name | `os.path.join` | strong |
| 1 | the full name but for case | `pyobject_malloc` | strong |
| 2 | the name's last component or components | `Popen`, `Path.exists` | strong |
| 3 | the whole title, if no other entry of that kind has the same one but for case | `virtual environment` | strong |
| 4 | the last components but for case | `popen` | strong |
| 5 | the start of the name or of a later component | `lru_c`, `path ex` | weak |
| 6 | the start of a title, or a whole title several entries share | `examples` | weak |
| 7 | words in order, each starting a part of the name between `.`, `_` and `-`; or words in any order, each starting a word of the title | `lru cache` | weak |
| 8 | anywhere inside | `malloc` | weak |

Within a class the shorter name comes first, then pages, then the order of the
file. Two entries leading to the same page and anchor are one result, in the
better class. A query of one character is matched by classes 0 to 4 only.

Whether a title is shared goes by its text and not its words, so "C", "C++" and
"C#" are three titles. Kinds are told apart by their place in `kinds`, not their
label, which a project's entity type may share with `term`. `C` then finds all
three in class 3, the shortest first.

The list a reader sees is:

1. at most **five** names above full text: the **strong** ones, or, if there is
   none and the query is a single word, those of **class 5** — a name still
   being typed;
2. the full-text results;
3. all remaining names.

So several words put a name above full text only if they *are* that name or
title, and names never take more than five rows there. A title shared
by several entries is not strong because it says nothing about where to go:
CPython has over 700 of them, such as "Examples" and "Exceptions".

### 3. The contract of `search_symbols.js`

One UTF-8 file at the site root, holding a single call:

```js
rinxSearchSymbols({
  "version": 1,
  "kinds": [["term", "title"], ["function", "name"], ["C function", "name"],
            ["Requirement", "name"], ["section", "title"]],
  "pages": [["library/json.html", "json — JSON encoder and decoder"]],
  "entries": [["JSON object", 0, 0, "term-JSON-object"],
              ["json.dumps", 1, 0, "py:function:json.dumps"],
              ["PyJSON_Dumps", 2, 0, "c:function:PyJSON_Dumps"],
              ["REQ_001", 3, 0, "entity-REQ_001", "Stop within 40 m"],
              ["Basic Usage", 4, 0, "basic-usage"]]
});
```

- **`version`** is 1. A script that finds another version offers full text only.
- **`kinds`** is a list of `[label, style]`. The label is what the reader sees
  beside a result. The style says how the text is matched: `"name"` (classes 0,
  1, 2, 4, 5, 7, 8) or `"title"` (3, 6, 7, 8). The script knows no kind by
  name, so a new object type or a project's own entity type needs no change
  there. Only kinds with entries are listed, in this order:
  1. `term`, a title;
  2. the object types, names, in the order of `ObjectType`: a Python one by its
     type (`function`), a C one with its language (`C function`), and `option`;
  3. the entity types by name, names, labelled as the schema labels them;
  4. `section`, a title;
  5. `index entry`, a title.
- **`pages`** is a list of `[path, title]`, sorted by path: one per document,
  but for those with `:no-search:` that define no object (§7).
  The path is that of the page below the site root, with `/` and *not*
  percent-encoded. The title is plain text, or the path without `.html` where
  the document has none. Every page is searchable by its title, as if it were
  an entry labelled `page` with no anchor; it is not repeated in `entries`.
  An **empty title** is that of a page listed for its objects only: it is not
  searchable, and beside its entries the reader sees its path.
  Pages no document is (`genindex.html`, `search.html`) are not listed.
- **`entries`** is a list of `[name, kind, page, anchor]`, with `kind` and
  `page` indexes into the lists above. The anchor is the element's `id` without
  `#`, not percent-encoded and never empty. An **optional fifth** element is a
  title, matched like one (its uniqueness counted within the kind) and shown
  beside the name. Entries are sorted by kind, then name, page and anchor,
  comparing strings by code point, and an entry equal to another is written
  once.

What becomes an entry:

| | name | anchor | |
|---|---|---|---|
| object | the qualified name, as defined | `py:function:json.dumps` | one entry per document defining it, see below |
| option | the qualified name (`trace.--file`) | `std:cmdoption:trace.--file` | each spelling is an entry |
| term | the term | `term-…` | one entry per document defining it, see below |
| entity | its id | `rinx_ast::entity_anchor(id)` | the fifth element is its title, if it has one |
| section | the heading as plain text | its id | not the heading that is the page's title |
| index entry | `primary`, or `primary; subentry` | `index-…` | see below |

An object or a glossary term two definitions claim is not in
`DefinedNames::domain_objects` or `glossary_terms` but in
`ambiguous_definitions`: a reference to it is ambiguous, but a reader searching
for it wants to see every place. Both come from both. An entity whose id is
claimed twice has no record left and is omitted. An entity's anchor is not
looked up through `target_anchor`, which knows targets by their lowercased name
and so confuses `REQ_001` with a label `req_001`.

A document with a single level-1 heading has it as its title, and its outline
does not hold it. With several, the first is the title: it is skipped, and the
sections below it are kept.

`genindex_entries` also holds what the other rows cover. Left out are therefore
an entry whose page and anchor are those of an object or term; one whose text,
ignoring case, is the title of its page or a section or term on it; and those a
registry role (`:pep:`, `:rfc:`) makes, 1,740 on CPython, which say where a
document is cited, not where it is explained. Such an entry carries no mark, so
the rule is: its `primary` is a registry's `index_group()` and it has a
subentry. One written by hand in that form is left out too. `see` and `seealso` entries lead
nowhere and are left out as well. Labels are not entries: the reader never sees
one, and what it marks has its own.

Leaving out index entries altogether changes no score and saves 8 % of the
file. They stay because an author who wrote `.. index:: garbage collection`
said what readers will look for.

**From an entry to a link.** The template gets
`search = {script, root, page_href}`, each relative to the page as `css_path`
is, and is undefined where search is off. `script` is `search.js`, `page_href`
is `search.html`. `root` leads to the site root and **always ends in `/`**; for a page at the
root it is `./`, never empty, since an empty reference means the page itself.
The link is

```js
root + encodeURI(path).replace(/[?#]/g, encodeURIComponent)
     + (anchor ? "#" + encodeURI(anchor) : "")
```

The site-root files are `search.js`, `search_symbols.js`, `search.html` (the
full list, reading `?q=`) and `_search/`, Pagefind's bundle. `search.html`
loads `search.js` from its own body and carries the root and its address on the
element for the results, so it also works with a template that ignores
`search`. With one that loads the script too, the page loads it twice.

For CPython the file has 20,181 entries and 524 pages: **1.29 MB, 225 KB
gzipped**. Chrome fetches and evaluates it in 40 ms and prepares it in 30 ms;
a query takes 7 ms (median) to 16 ms, scanning every entry. That is cheap
enough to load it when the dialog first opens and to need no index structure.
Writing `$` for the name inside an anchor, as `objects.inv` does, would save
44 KB gzipped, and is not worth a rule both sides must get right.

### 4. Full text: two attributes on each object

A domain object's `<dt>` with an `id` names the object for Pagefind:

```html
<dt id="py:function:os.path.join" data-pagefind-title="os.path.join"
    data-pagefind-index-attrs="data-pagefind-title">
```

`data-pagefind-title` makes the object a result of its own below its page, with
its full name as title and a link to its anchor. `data-pagefind-index-attrs`
puts the full name into the text, where the page only says `join(path, …)`. An
excerpt can therefore start with it. The value is the qualified name the `id`
ends in; an object's `<dt>` without an `id` gets neither attribute, and nor does
a glossary term's. Where one line describes several options (`-c, --compress`),
only the first has the `<dt>`'s `id`; the others are found by name.

**The script picks the sub-result to link to**: one whose title, ignoring case,
is a word of the query or ends in `.` and that word, otherwise Pagefind's
highest score. This matters more than any markup. For Pagefind alone, over all
22 names, 6 names with further words and 17 prose queries:

| Markup on `<dt>` | names, first | names, top five | right page links to the object | mixed, first | prose, first | page growth, raw | gzipped |
|---|---|---|---|---|---|---|---|
| none | 13 | 18 | 0 | 3 | 11 | | |
| title only | 13 | 18 | 17 | 3 | 11 | 0.99 % | 1.06 % |
| **title and indexed attribute** | 16 | 19 | 19 | 5 | 9 | **2.05 %** | **1.36 %** |
| the same and `weight="10"` | 15 | 20 | 20 | 5 | 9 | 2.62 % | 1.53 % |
| attribute "os.path.join join" on a weighted child | 16 | 20 | 20 | 5 | 8 | 3.38 % | 2.91 % |
| the name as inserted text, weight 10 | 17 | 19 | 19 | 5 | 10 | visible text | |

Without the script's rule, the bold row links to the object for 7 of the 22
names and for none of the mixed queries.

With the symbols on top all variants score alike on names and prose, except
that inserted text loses one prose query from the top five. What the
indexed attribute adds is the mixed query, such as `subprocess.run timeout`,
which no name matches. Both attributes together cost 1.2 MB over all pages
(90 KB gzipped).
`data-pagefind-weight` is left out. Pagefind puts an indexed attribute into the
*parent's* text, so a weight on the same element raises the signature's
parameters and not the name.

The attributes are on the published pages too, unless the site has no search.
Keeping them out would mean rendering each body twice or editing the HTML
afterwards, to save 1.4 %.

### 5. Pagefind's bundle

`_search/` keeps `pagefind.js`, `pagefind-worker.js`, `pagefind-entry.json`,
`*.pf_meta`, `wasm.*.pagefind`, `index/` and `fragment/` (and `filter/`, should
a page ever define one). The build deletes `pagefind-ui.*`,
`pagefind-modular-ui.*`, `pagefind-component-ui.*` and `pagefind-highlight.js`,
434 KB nobody loads; searching works without them. It adds `LICENSES.txt`, the
notices of the projects whose code is in the scripts and WebAssembly modules,
as Pagefind writes none (`THIRD_PARTY.md`).

- `wasm.unknown.pagefind` must stay. English never loads it, but a language
  Pagefind has no stemmer for loads nothing else, and fails without it.
- `pagefind-worker.js` could go, since Pagefind falls back to the page's own
  thread. It stays so that typing doesn't stutter.

The script imports `new URL(root + "_search/pagefind.js", location.href)` and
then sets one option before `init()`:

```js
await pagefind.options({ baseUrl: new URL(root, location.href).pathname });
```

`basePath` needs no setting, being derived from the address of `pagefind.js`.
`baseUrl` does: Pagefind derives it only for a bundle named `pagefind/`, and
otherwise assumes `/`, so below `/rinx/v1/` every link would miss the prefix. A
relative `baseUrl` is mangled (`/../../library/…`). Result URLs come
percent-encoded and are used as they are.

`--keep-index-url` is passed, as `file://`-style links to `index.html` are what
rinx writes everywhere.

Pagefind numbers the pages in the order the file system lists them, and the
numbers are in the index: the same pages, copied to a `tmpfs` in two orders,
gave different bytes. Its command line has no option for the order. The build
therefore uses the service mode of the same binary, which Pagefind's own
Node.js and Python packages drive, and adds one page after the other, sorted by
path (`rules/pagefind/index_pages.sh.tpl`). Two runs over the same pages then
give identical bytes, whatever the file system.

A site with nothing to index makes Pagefind's command line fail, and a bundle
without a language makes `pagefind.js` throw. The build then indexes a page
whose only word is a letter of Linear A, so the bundle works and finds nothing.

**What Pagefind reads** is not the published page but a file `rinx render
--search-output` writes beside it: the body in a bare `<html>`, with the page's
title in a `<title data-pagefind-meta="title">`. This file is the cache firewall
in front of the indexing. So it leaves out the template, and of the body what
repeats other text or changes with the navigation: the list of a `toctree` or
`contents` directive, the section numbers of `:numbered:`, and an equation's
number and permalink. The renderer notes these pieces as it writes them, so the
body is still rendered once. The number of a figure's caption and the text of a
`:numref:` stay: they are what the page says. Reordering numbered chapters
therefore builds the index again on a site with `numfig`, or with a `:numref:`
to a numbered section, which needs no `numfig`.

It leaves out three more pieces, whose markup is the same wherever it occurs:
the line numbers of code, the TeX source inside an equation's MathML, and the
bytes of an embedded image. And since Pagefind joins the text of neighbouring
inline elements, it puts a space between the type, title and id in an entity's
header, which only the stylesheet sets apart.

Pagefind takes a section to end at the next heading. Where a page goes on behind
an embedded text (ADR-054, section 6), or behind a domain object with sections
in its content, the file therefore repeats the heading
around it, empty and with its title in `data-pagefind-title`: what follows is
found in the right section, and no word counts twice.

Raw HTML, which only Markdown can hold (ADR-054), says nothing to Pagefind: a
single `data-pagefind-body` would take every page without one out of the index.
In this file, and never on the page, the names of such attributes are therefore
broken, and the tags `<html>`, `<head>` and `<body>` renamed: Pagefind stops
reading at a stray one, which a browser ignores. This is done to the text of the
raw HTML alone, wherever such a name stands in it, and not only where a tag is
open: a comment or a quoted value may start in one piece of raw HTML and end in
another. `data-pagefind-` becomes `data-pagefind&#45;`, which shows the same in a
text and is no attribute of Pagefind's in a tag. Scripts, styles and comments are passed over by Pagefind
itself, and what an unclosed one swallows cannot be read on the page either.

For CPython the bundle is 8.4 MB, and a search takes 50 ms (median) on a local
server. A search loads only the parts it needs. Indexing takes 6 s and
about 550 MB of memory at its peak. The command line takes 3 s, as it parses
pages in parallel: that is the price of the order.

### 6. One list from two searches

Names are shown at once, and the full text is asked 100 ms after the last key.
Its results are put between the names (§2) when they arrive:

- A place is one row, where it comes first. A full-text result leading where a
  name above already leads is dropped. The heading that is the page's title
  counts as the page.
- While better results may still come before the first row, none is selected,
  and Enter opens the search page. Once the reader has moved to one of the
  lower names, the full text goes below the names shown instead, so that the
  selected row stays where it is.
- The dialog shows at most ten full-text results and the search page twenty at a
  time. Only the pages shown are fetched.
- A place found by name and by text is only known to be one once its text is
  fetched. While one may still be counted twice, the status line says "About N
  results" and the button just "Show more". The status line keeps the first such
  N until the number is certain, so that a screen reader is not told every
  correction.
- Pagefind keeps quiet about a part of its index it cannot load, and finds
  nothing in it. So after an empty answer the script fetches
  `pagefind-entry.json`, which holds a hash of the index, past the cache. If it
  is gone or not the one the search was loaded with, the full text has failed.
- A row the pointer rests on may move when the full text comes, as "All results"
  does. A click on the row now under the pointer then only selects it.
- A query without a word (`:=`) is not given to Pagefind.

### 7. Pages left out, and the language

**`:no-search:`** at the head of a document, and its older name `:nosearch:`,
leave it out of the search, whatever value they have, but for the objects it
defines. That is what Sphinx does: it indexes such a page as an empty document
without a title, and lists objects apart from that. Its glossary terms are gone
too, since Sphinx's search doesn't take a term for an object (`searchprio=-1`)
and finds it as text and index entry only.

- Its search file is a page with no text, so Bazel gets the output it declared.
  The published page doesn't change.
- `search_symbols.js` has its objects, options and entities, but not its title,
  sections, terms and index entries. An entity is an object of rinx's own.
  `ProjectIndex::no_search_documents` names these documents, and is written
  only where there is one.

**`search = false`** in a library's `rinx_parser.toml` does the same for all its
documents. It was added when these decision records became pages, which would
otherwise stand above the guides: with them in the search, 37 of 38 queries
about rinx had a record among the first five results. The parser adds the field, so
no later step knows of the setting. Front matter in each record would have been
a table at its top on GitHub, and easy to forget in a new one.

`Document::is_left_out_of_search` answers for both. The class `no-search`, with
which Sphinx skips a part of a page, is not supported.

**`language`** in `rinx.toml` is the `lang` of every page and search file.
Pagefind makes an index for each language it finds, with the stemmer of that
language if it has one, and the script loads the one for the page's `lang`: the
same tag, else the tag's first part, else the index with the most pages. So a
template with a fixed `lang="en"` on a German site still loads the German one.
Since all search files of a site have one language, there is only ever one.

The value is checked for the form of a BCP 47 tag, after Sphinx's `_` became
`-`. A library for tags (`oxilangtag`, `icu_locale_core`) would add a dependency
for a check of a few lines, and wouldn't know Sphinx's `sr@latin`. Labels of
rinx's own stay English: translating them is a feature of its own.

## Alternatives considered

- **Linking the `pagefind` crate.** 90 new crates, among them `selectors`,
  `cssparser` and `dtoa-short` (MPL-2.0) and `lol_html` (BSD-3-Clause), against
  the rule that linked dependencies are MIT or Apache-2.0.
- **MiniSearch**, in the browser over an index built beforehand. One index of
  12.5 MB, 3.3 MB gzipped, loaded before the first answer — four times
  Sphinx's. It had 9/14 names first and 14/14 in the top five, and 6/8 prose
  queries first but 7/8 in the top five, judged by slightly looser expected
  pages. Building it needs JavaScript in the
  build, or a second implementation of its format.
- **A full-text index of our own.** Works from `file://` if loaded by
  `<script>`, but then it is one file, as Sphinx's is. Stemming for each
  language, splitting into chunks, excerpts and ranking are what Pagefind
  already is, and its results on prose left nothing to gain.
- **Algolia DocSearch.** Not tested. It is a hosted service: it needs an
  application per site, a crawler that reaches the published pages, and sends
  every query to a third party. It cannot serve a private site, a pull-request
  preview or a local build.
- **Pagefind only**, with tuned markup or its ranking options. See the tables:
  no variant reaches the combined result, and nothing works from `file://`.

## Consequences

- A published site grows: CPython from 58 MB of HTML to about 69 MB with the
  bundle (8.4 MB), the symbols (1.3 MB) and the attributes (1.2 MB).
- The search page and dialog are rinx's own code, as Pagefind's UI could not
  show names first.
- The ranking exists once, in `search.js`. The build only lists facts, so
  changing the ranking invalidates no cached action but copying that file.
- An index rebuilt after any change of a name or title is a cheap projection of
  the project index, but Pagefind reads every page's body. That action is
  behind a cache firewall: it sees bodies only, not templates or navigation.
- `scripts/search_quality.py` runs the queries on a built site and scores them,
  in the CPython benchmark of every pull request too. It informs only: the
  score fails nothing, as it takes a person to judge what a change is worth.
- Bazel cannot bring a browser, so what needs one is tested outside its tests:
  `tests/test_search_browser.sh` searches the built documentation in the Chrome
  of the machine, over HTTP and from disk, and fails where there is none.

## Limitations

- Pagefind's plain binary doesn't split Chinese, Japanese or Korean text into
  words. Its *extended* build does, and is larger. Names and titles are still
  found there as substrings.
- Pagefind drops whitespace from an `id`, so a full-text link to an option whose
  name has some (`<file> ... <fileN>`) opens the page at its top. The symbol
  index is not affected.
- Where no page has a word, Pagefind looks for the longest one it starts with,
  and has no option against it. A word nobody wrote (`qqqq`) thus finds
  unrelated pages. `search.js` shows no full text if none of the first pages has
  the start of a typed word: two to four letters, by the length of the word.
  That keeps other forms (`mappings`, `map`) and compounds (`filesystems`,
  `file`), and also some unrelated words (`formidable`, `form`). Of several
  words one is enough, and scripts without case are not judged.
  Lost are forms that start differently, if all of the first pages have only
  such a one: `dying` for `die`, Dutch participles (`gedeeld` for `deel`).
- A part of the index that cannot be loaded goes unnoticed if the rest has a
  result, or if `pagefind-entry.json` is still the same, as when only some files
  of a site were copied. Those words are then not found.
- No synonyms (`catching` for `handling`) and no typing errors in names.
- Highlighting matches on the opened page, search across versions or sites,
  hosted or AI search, and search in the editor preview are left out.
