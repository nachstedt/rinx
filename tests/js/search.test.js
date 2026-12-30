// Tests for assets/search.js's pure functions: `bazel test //tests/js:all`.
"use strict";

const assert = require("node:assert/strict");
const { test } = require("node:test");
const search = require("./search.js");

const KINDS = [
  ["term", "title"],
  ["function", "name"],
  ["Requirement", "name"],
  ["section", "title"],
];
const [TERM, FUNCTION, REQUIREMENT, SECTION] = KINDS.keys();

// An index of the given entries; `pages` defaults to one no query here finds.
function indexOf(entries, pages = [["p.html", "Zzz"]]) {
  return search.prepareIndex({ version: 1, kinds: KINDS, pages, entries });
}

// An index of names, each with an anchor of its own.
function indexOfNames(...names) {
  return indexOf(names.map((name, position) => [name, FUNCTION, 0, `a${position}`]));
}

function found(index, typed) {
  return search.findMatches(index, search.readQuery(typed)).map((match) => match.entry.name);
}

// The class the only entry of an index matches in, or null.
function rankOf(entry, typed) {
  const [match] = search.findMatches(indexOf([entry]), search.readQuery(typed));
  return match ? match.rank : null;
}

function groups(index, typed) {
  const { above, remaining } = search.searchNames(index, search.readQuery(typed));
  return [above, remaining].map((entries) => entries.map((entry) => entry.name));
}

function marked(text, typed) {
  return search
    .markMatches(text, search.readQuery(typed))
    .map((piece) => (piece.isMatch ? `[${piece.text}]` : piece.text))
    .join("");
}

test("readQuery drops what surrounds a name in code and prose", () => {
  // Given
  const typed = [
    "foo", "  foo ", "foo(", "foo()", "foo ( )", '"foo"', "'foo'", "“foo”", '"foo()"', "@foo", "~foo", "~~foo",
    '"foo',
  ];

  // When
  const texts = typed.map((text) => search.readQuery(text).text);

  // Then
  assert.deepEqual(texts, typed.map(() => "foo"));
});

test("readQuery keeps parentheses and quotes within the text", () => {
  // Given / When / Then
  assert.equal(search.readQuery("f(x) and g").text, "f(x) and g");
  assert.equal(search.readQuery("don't").text, "don't");
});

test("readQuery separates components by dots, colons or spaces", () => {
  // Given / When / Then
  for (const typed of ["os.path.join", "os::path::join", "os path  join", ".os.path.join."]) {
    assert.equal(search.readQuery(typed).name, "os.path.join", typed);
  }
});

test("readQuery reads nothing from an empty query or lone punctuation around names", () => {
  // Given / When / Then
  for (const typed of ["", "   ", "()", '""', "@"]) {
    assert.equal(search.readQuery(typed).text, "", typed);
    assert.deepEqual(found(indexOfNames("foo"), typed), [], typed);
  }
});

test("prepareIndex refuses a version it does not know", () => {
  // Given
  const data = { version: 2, names: "in another format" };

  // When / Then
  assert.equal(search.prepareIndex(data), null);
});

test("prepareIndex makes every page an entry without an anchor", () => {
  // Given
  const index = indexOf([], [["guide/a.html", "Getting started"]]);

  // When
  const [match] = search.findMatches(index, search.readQuery("getting started"));

  // Then
  assert.equal(match.entry.kind, "page");
  assert.equal(match.entry.anchor, "");
  assert.equal(match.entry.page.path, "guide/a.html");
});

test("a page listed without a title is found by its entries only", () => {
  // Given — a document with `:no-search:` that defines an object
  const index = search.prepareIndex({
    version: 1,
    kinds: [["function", "name"]],
    pages: [["api.html", ""]],
    entries: [["load", 0, 0, "py:function:load"]],
  });
  const matches = (typed) => search.findMatches(index, search.readQuery(typed));

  // When
  const [match, ...others] = matches("load");

  // Then — the row says where the function is by the page's path
  assert.equal(index.entries.length, 1);
  assert.deepEqual(others, []);
  assert.deepEqual(matches("api"), []);
  assert.equal(search.resultRow(match.entry, "./").where, "api.html");
});

test("the design's example of an index is found by every kind", () => {
  // Given — docs/decisions/053-search.md, §3
  const index = search.prepareIndex({
    version: 1,
    kinds: [
      ["term", "title"], ["function", "name"], ["C function", "name"], ["Requirement", "name"],
      ["section", "title"],
    ],
    pages: [["library/json.html", "json — JSON encoder and decoder"]],
    entries: [
      ["JSON object", 0, 0, "term-JSON-object"],
      ["json.dumps", 1, 0, "py:function:json.dumps"],
      ["PyJSON_Dumps", 2, 0, "c:function:PyJSON_Dumps"],
      ["REQ_001", 3, 0, "entity-REQ_001", "Stop within 40 m"],
      ["Basic Usage", 4, 0, "basic-usage"],
    ],
  });

  // When
  const kindOf = (typed) => search.findMatches(index, search.readQuery(typed))[0].entry.kind;

  // Then
  assert.equal(kindOf("json object"), "term");
  assert.equal(kindOf("dumps"), "function");
  assert.equal(kindOf("pyjson_dumps"), "C function");
  assert.equal(kindOf("stop within 40 m"), "Requirement");
  assert.equal(kindOf("usage"), "section");
  assert.equal(kindOf("json encoder and"), "page");
});

test("a name matches in the classes of the design, best first", () => {
  // Given
  const cases = [
    ["os.path.join", "os.path.join", 0],
    ["PyObject_Malloc", "pyobject_malloc", 1],
    ["subprocess.Popen", "Popen", 2],
    ["pathlib.Path.exists", "Path.exists", 2],
    ["os.path.join", "path join", 2],
    ["std::vector::push_back", "vector::push_back", 2],
    ["trace.--file", "--file", 2],
    ["subprocess.Popen", "popen", 4],
    ["functools.lru_cache", "lru_c", 5],
    ["functools.lru_cache", "func", 5],
    ["os.path.exists", "path ex", 5],
    ["functools.lru_cache", "lru cache", 7],
    ["functools.lru_cache", "cache", 7],
    ["functools.lru_cache", "cache lru", null],
    ["pymalloc_stats", "malloc", 8],
    ["os.path.join", "split", null],
  ];

  // When / Then
  for (const [name, typed, rank] of cases) {
    assert.equal(rankOf([name, FUNCTION, 0, "a"], typed), rank, `${typed} in ${name}`);
  }
});

test("a title matches in the classes of the design, best first", () => {
  // Given
  const cases = [
    ["Virtual environment", "virtual ENVIRONMENT", 3],
    ["Basic usage", "basic", 6],
    ["Basic usage", "basic us", 6],
    ["Basic usage of json", "json basic", 7],
    ["Basic usage of json", "usage", 7],
    ["Basic usage", "sage", 8],
    ["Basic usage", "advanced", null],
    ["Reading & writing", "reading writing", 3],
    ["Input and output", "input/output", 7],
    ["Input/output", "input output", 3],
    ["json — JSON encoder", "json - json enc", 6],
    ["What’s new", "what's new", 3],
    ["İstanbul guide", "İstanbul", 6],
    ["İstanbul guide", "stanbul", 8],
    ["हम नदी दल", "हिन्दी", null],
  ];

  // When / Then
  for (const [title, typed, rank] of cases) {
    assert.equal(rankOf([title, SECTION, 0, "a"], typed), rank, `${typed} in ${title}`);
  }
});

test("a query with a symbol matches a title only by its very text", () => {
  // Given
  const cases = [
    ["C++", "c++", 3],
    ["C++ API", "C++", 6],
    ["Extending with C++", "C++", 8],
    ["Cats", "C++", null],
    ["C", "C++", null],
    ["C#", "c#", 3],
    ["**; operator", "**", 6],
    [":= (colon equals)", ":=", 6],
    ["annotation; ->", "->", 8],
    ["!=; operator", "!=", 6],
    ["//; operator", "//", 6],
    ["Reading & writing", "reading  & writing", 3],
    ["Reading and writing", "reading & writing", null],
    ["The --no-cache option", "--no-cache", 8],
    ["No cache", "--no-cache", null],
  ];

  // When / Then
  for (const [title, typed, rank] of cases) {
    assert.equal(rankOf([title, SECTION, 0, "a"], typed), rank, `${typed} in ${title}`);
  }
});

test("isLiteral sees symbols, but not the punctuation of names and prose", () => {
  // Given
  const literal = ["C++", "c++ api", ":=", "->", "a -> b", "...", "--file", "operator()", "*args", "std:", "a & b"];
  const words = ["C", "input/output", "a+b", "os.path", ".a.", "std::string", "::a", "std::", "json, xml",
    "what's", "lru-cache", "a - b", "json — json", "__init__", "हिन्दी"];

  // When / Then
  for (const text of literal) {
    assert.equal(search.isLiteral(text), true, text);
  }
  for (const text of words) {
    assert.equal(search.isLiteral(text), false, text);
  }
});

test("titles differing in a symbol don't make each other weak", () => {
  // Given
  const index = indexOf([
    ["C++", SECTION, 0, "cpp"],
    ["C#", SECTION, 0, "csharp"],
    ["C", SECTION, 0, "c"],
  ]);

  // When / Then
  assert.deepEqual(groups(index, "C++"), [["C++"], []]);
  assert.deepEqual(groups(index, "C#"), [["C#"], []]);
  assert.equal(groups(index, "c")[0][0], "C");
});

test("a title is unique within its kind, whatever the kinds are called", () => {
  // Given — an entity type labelled as the terms and one labelled as the pages
  const index = search.prepareIndex({
    version: 1,
    kinds: [["term", "title"], ["term", "name"], ["page", "name"]],
    pages: [["p.html", "Braking"]],
    entries: [
      ["Brake", 0, 0, "term-Brake"],
      ["Braking", 0, 0, "term-Braking"],
      ["R1", 1, 0, "entity-R1", "Brake"],
      ["P1", 2, 0, "entity-P1", "Braking"],
    ],
  });
  const ranks = (typed) =>
    search.findMatches(index, search.readQuery(typed)).map((match) => match.rank);

  // When / Then
  assert.deepEqual(ranks("brake"), [3, 3]);
  assert.deepEqual(ranks("braking"), [3, 3, 3]);
});

test("a call operator is found with its parentheses", () => {
  // Given
  const index = indexOfNames("Foo::operator()", "Foo::operator+", "my_operator");

  // When / Then
  assert.deepEqual(found(index, "Foo::operator()"), ["Foo::operator()"]);
  assert.deepEqual(found(index, "operator()"), ["Foo::operator()"]);
  assert.deepEqual(found(index, "operator("), ["Foo::operator()"]);
  assert.deepEqual(found(index, "operator()()"), ["Foo::operator()"]);
  assert.deepEqual(found(index, "my_operator()"), ["my_operator"]);
});

test("the words of an option and a single colon belong to the name", () => {
  // Given
  const index = indexOfNames("pip.--no-cache-dir", "a:b");

  // When / Then
  assert.deepEqual(groups(index, "--no-cache"), [["pip.--no-cache-dir"], []]);
  assert.equal(rankOf(["pip.--no-cache-dir", FUNCTION, 0, "a"], "no-dir"), 7);
  assert.equal(rankOf(["pip.--no-cache-dir", FUNCTION, 0, "a"], "cache dir"), 7);
  assert.equal(rankOf(["a:b", FUNCTION, 0, "a"], "b"), null);
  assert.equal(rankOf(["a:b", FUNCTION, 0, "a"], "a::b"), null);
});

test("the classes order the results", () => {
  // Given — the index in the reverse of the expected order
  const index = indexOf([
    ["xpopenx", FUNCTION, 0, "inside"],
    ["my_popen", FUNCTION, 0, "words"],
    ["Popen objects", SECTION, 0, "title-prefix"],
    ["popen_more", FUNCTION, 0, "name-prefix"],
    ["a.POPEN", FUNCTION, 0, "last-ignoring-case"],
    ["popen", TERM, 0, "whole-title"],
    ["a.Popen", FUNCTION, 0, "last"],
    ["POPEN", FUNCTION, 0, "full-ignoring-case"],
    ["Popen", FUNCTION, 0, "full"],
  ]);

  // When
  const matches = search.findMatches(index, search.readQuery("Popen"));

  // Then
  assert.deepEqual(matches.map((match) => match.rank), [0, 1, 2, 3, 4, 5, 6, 7, 8]);
  assert.deepEqual(matches.map((match) => match.entry.anchor), [
    "full", "full-ignoring-case", "last", "whole-title", "last-ignoring-case", "name-prefix",
    "title-prefix", "words", "inside",
  ]);
});

test("a title several entries of a kind share is only a weak match", () => {
  // Given — "Examples" twice as a section and once as a term
  const index = indexOf([
    ["Examples", SECTION, 0, "examples"],
    ["examples", SECTION, 0, "examples-2"],
    ["Examples", TERM, 0, "term-examples"],
  ]);

  // When
  const matches = search.findMatches(index, search.readQuery("examples"));

  // Then
  assert.deepEqual(matches.map((match) => [match.entry.anchor, match.rank]), [
    ["term-examples", 3],
    ["examples", 6],
    ["examples-2", 6],
  ]);
});

test("an entity is found by its id and by its title", () => {
  // Given
  const entity = ["REQ_001", REQUIREMENT, 0, "entity-REQ_001", "Stop within 40 m"];

  // When / Then
  assert.equal(rankOf(entity, "REQ_001"), 0);
  assert.equal(rankOf(entity, "stop within 40 m"), 3);
  assert.equal(rankOf(entity, "stop"), 6);
});

test("within a class the shorter name wins, then a page, then the order of the index", () => {
  // Given
  const index = indexOf(
    [
      ["Logging guide", SECTION, 0, "long"],
      ["Logging b", SECTION, 0, "b"],
      ["Logging a", SECTION, 0, "a"],
    ],
    [["p.html", "Logging c"]],
  );

  // When / Then
  assert.deepEqual(found(index, "logging"), ["Logging c", "Logging b", "Logging a", "Logging guide"]);
});

test("entries leading to one place are one result, in the better class", () => {
  // Given
  const index = indexOf([
    ["trace.--count", FUNCTION, 0, "option"],
    ["trace.-c", FUNCTION, 0, "option"],
    ["json.-c", FUNCTION, 0, "other"],
  ]);

  // When / Then
  assert.deepEqual(found(index, "-c"), ["json.-c", "trace.-c"]);
});

test("an object defined on two pages is found on both", () => {
  // Given
  const index = indexOf(
    [
      ["json.dumps", FUNCTION, 0, "py:function:json.dumps"],
      ["json.dumps", FUNCTION, 1, "py:function:json.dumps"],
    ],
    [["library/json.html", "JSON"], ["old/json.html", "JSON (old)"]],
  );

  // When
  const { above } = search.searchNames(index, search.readQuery("dumps"));

  // Then
  assert.deepEqual(
    above.map((entry) => search.resultRow(entry, "./")).map((row) => [row.href, row.where]),
    [
      ["./library/json.html#py:function:json.dumps", "JSON"],
      ["./old/json.html#py:function:json.dumps", "JSON (old)"],
    ],
  );
});

test("a query of one character finds only strong matches", () => {
  // Given
  const index = indexOf([
    ["a.x", FUNCTION, 0, "last"],
    ["xylophone", FUNCTION, 0, "prefix"],
    ["X files", SECTION, 0, "title"],
    ["X", SECTION, 0, "shared"],
    ["x", SECTION, 0, "shared-2"],
  ]);

  // When / Then
  assert.deepEqual(found(index, "x"), ["a.x"]);
  assert.deepEqual(found(index, "x."), ["a.x"]);
});

test("a title without words is compared as it is", () => {
  // Given
  const index = indexOf([
    ["...", TERM, 0, "term-..."],
    [">>>", TERM, 0, "term-0"],
  ]);

  // When / Then
  assert.deepEqual(found(index, "..."), ["..."]);
  assert.deepEqual(found(index, ">>"), [">>>"]);
  assert.deepEqual(found(index, ".."), ["..."]);
  assert.deepEqual(found(index, "."), []);
});

test("characters special to a regular expression or an object find only themselves", () => {
  // Given
  const index = indexOfNames("a.b", "operator[]", "constructor");

  // When / Then
  assert.deepEqual(found(index, ".*"), []);
  assert.deepEqual(found(index, "[]"), ["operator[]"]);
  assert.deepEqual(found(index, "__proto__"), []);
  assert.deepEqual(found(index, "constructor"), ["constructor"]);
});

test("searchNames puts at most five strong matches above", () => {
  // Given
  const index = indexOfNames("a.run", "b.run", "c.run", "d.run", "e.run", "f.run", "runner");

  // When
  const [above, remaining] = groups(index, "run");

  // Then
  assert.deepEqual(above, ["a.run", "b.run", "c.run", "d.run", "e.run"]);
  assert.deepEqual(remaining, ["f.run", "runner"]);
});

test("searchNames puts the last component above in any case, even of one character", () => {
  // Given
  const index = indexOfNames("subprocess.Popen", "popen_more", "math.E");

  // When / Then
  assert.deepEqual(groups(index, "popen"), [["subprocess.Popen"], ["popen_more"]]);
  assert.deepEqual(groups(index, "e"), [["math.E"], []]);
});

test("searchNames lifts no title for a single word starting it", () => {
  // Given
  const index = indexOf([
    ["logging_more", FUNCTION, 0, "name"],
    ["Logging guide", SECTION, 0, "title"],
  ]);

  // When / Then
  assert.deepEqual(groups(index, "logging"), [["logging_more"], ["Logging guide"]]);
  assert.deepEqual(groups(index, "logging g"), [[], ["Logging guide"]]);
});

test("searchNames puts no weak match above when there is a strong one", () => {
  // Given / When / Then
  assert.deepEqual(groups(indexOfNames("a.run", "runner"), "run"), [["a.run"], ["runner"]]);
});

test("searchNames puts the start of a name above only for a single word", () => {
  // Given
  const index = indexOfNames("lru_cache", "os.path.exists", "my_lru");

  // When / Then
  assert.deepEqual(groups(index, "lru"), [["lru_cache"], ["my_lru"]]);
  assert.deepEqual(groups(index, "path ex"), [[], ["os.path.exists"]]);
});

test("startPartsInOrder needs every word, in order", () => {
  // Given / When / Then
  assert.equal(search.startPartsInOrder(["lru", "ca"], "functools.lru_cache"), true);
  assert.equal(search.startPartsInOrder(["ca", "lru"], "functools.lru_cache"), false);
  assert.equal(search.startPartsInOrder(["lru", "lru"], "functools.lru_cache"), false);
  assert.equal(search.startPartsInOrder([], "functools.lru_cache"), false);
});

test("linkTo encodes what an address cannot hold and keeps the rest", () => {
  // Given
  const cases = [
    ["./", "index.html", "", "./index.html"],
    ["../../", "library/json.html", "py:function:json.dumps", "../../library/json.html#py:function:json.dumps"],
    ["./", "what?/c#.html", "", "./what%3F/c%23.html"],
    ["./", "100% größe.html", "a b%", "./100%25%20gr%C3%B6%C3%9Fe.html#a%20b%25"],
    ["./", "javascript:alert(1)", "", "./javascript:alert(1)"],
  ];

  // When / Then
  for (const [root, path, anchor, link] of cases) {
    assert.equal(search.linkTo(root, path, anchor), link);
  }
});

test("resultsLink and withQuery carry a query through an address unchanged", () => {
  // Given
  const typed = "a&b=c #1 50% +ü";

  // When
  const link = new URL(search.resultsLink("../search.html", ` ${typed} `), "https://example.org/x/y.html");
  const address = new URL(search.withQuery("https://example.org/search.html?q=old&n=1", typed));

  // Then
  assert.equal(link.pathname, "/search.html");
  assert.equal(link.searchParams.get("q"), typed);
  assert.equal(address.searchParams.get("q"), typed);
  assert.equal(address.searchParams.get("n"), "1");
});

test("withQuery leaves no empty query behind", () => {
  // Given / When / Then
  assert.equal(search.withQuery("https://example.org/search.html?q=old", "  "), "https://example.org/search.html");
});

test("isSamePage sees through anchors, queries and shortened addresses", () => {
  // Given
  const base = "https://example.org/docs/";

  // When / Then
  assert.equal(search.isSamePage(`${base}a.html#x`, `${base}a.html?q=1#y`), true);
  assert.equal(search.isSamePage(`${base}index.html#x`, base), true);
  assert.equal(search.isSamePage(`${base}a.html`, `${base}a`), true);
  assert.equal(search.isSamePage(`${base}a.html`, `${base}b.html`), false);
  assert.equal(search.isSamePage(`${base}c++.html#x`, `${base}c%2B%2B.html`), true);
  assert.equal(search.isSamePage(`${base}50%25.html`, `${base}50%2525.html`), false);
  assert.equal(search.isSamePage("file:///s/a.html#x", "file:///s/a.html"), true);
  assert.equal(search.isSamePage("file:///s/a.html", "file:///t/a.html"), false);
});

test("resultRow shows an entry's page by title and a page by its path", () => {
  // Given
  const [page, entity] = indexOf(
    [["REQ_1", REQUIREMENT, 0, "entity-REQ_1", "Stop"]],
    [["a/b.html", "Brakes"]],
  ).entries;

  // When / Then
  assert.deepEqual(search.resultRow(entity, "../"), {
    href: "../a/b.html#entity-REQ_1",
    name: "REQ_1",
    isCode: true,
    title: "Stop",
    kind: "Requirement",
    where: "Brakes",
    excerpt: [],
  });
  assert.deepEqual(search.resultRow(page, "./"), {
    href: "./a/b.html",
    name: "Brakes",
    isCode: false,
    title: "",
    kind: "page",
    where: "a/b.html",
    excerpt: [],
  });
});

test("markMatches marks the query as a whole, best at a word's edges", () => {
  // Given
  const cases = [
    ["os.path.join", "path.join", "os.[path.join]"],
    ["os.path.join", "path join", "os.[path.join]"],
    ["pathlib.Path", "path", "pathlib.[Path]"],
    ["functools.lru_cache", "lru_c", "functools.[lru_c]ache"],
    ["pymalloc", "malloc", "py[malloc]"],
    ["xlru my_lru", "lru", "xlru my_[lru]"],
    ["Größe", "größ", "[Größ]e"],
  ];

  // When / Then
  for (const [text, typed, expected] of cases) {
    assert.equal(marked(text, typed), expected);
  }
});

test("markMatches marks each word where the text does not hold them together", () => {
  // Given / When / Then
  assert.equal(marked("Basic usage of json", "json basic"), "[Basic] usage of [json]");
  assert.equal(marked("functools.lru_cache", "lru cache"), "functools.[lru]_[cache]");
  assert.equal(marked("aaa", "aaa aa"), "[aaa]");
  assert.equal(marked("something else", "xyz"), "something else");
});

test("markMatches marks symbols with the word they belong to", () => {
  // Given
  const cases = [
    ["C and C++", "C++", "C and [C++]"],
    ["Foo::operator+", "operator+", "Foo::[operator+]"],
    ["Foo::operator()", "operator()", "Foo::[operator()]"],
    ["trace.--file", "--file", "trace.[--file]"],
    ["**; operator", "**", "[**]; operator"],
    ["a.b+c", "b+", "a.[b+]c"],
    ["os.path.join", "os::path", "[os.path].join"],
    ["i++ ++j", "++", "i[++] ++j"],
    ["b+c b+", "b+", "[b+]c b+"],
  ];

  // When / Then
  for (const [text, typed, expected] of cases) {
    assert.equal(marked(text, typed), expected);
  }
});

test("markMatches knows letters that change length in lower case, and combining marks", () => {
  // Given / When / Then
  assert.equal(marked("The İstanbul guide", "İstanbul"), "The [İstanbul] guide");
  assert.equal(marked("The İstanbul guide", "guide İstanbul"), "The [İstanbul] [guide]");
  assert.equal(marked("हिन्दी भाषा", "भाषा हिन्दी"), "[हिन्दी] [भाषा]");
});

test("markMatches keeps markup and special characters as text", () => {
  // Given
  const hostile = "<img src=x onerror=alert(1)>";

  // When
  const pieces = search.markMatches(hostile, search.readQuery("onerror"));

  // Then
  assert.equal(pieces.map((piece) => piece.text).join(""), hostile);
  assert.equal(marked("a ... b", "..."), "a [...] b");
  assert.equal(marked("a [x] b", ".*"), "a [x] b");
  assert.equal(marked("İstanbul json", "json"), "İstanbul [json]");
});

// A page as Pagefind describes it. A part is `[title, element, id, score]`.
function pageOf(url, title, parts, excerpt = "an <mark>excerpt</mark>") {
  return {
    url,
    meta: { title },
    excerpt,
    sub_results: parts.map(([name, element, id, score]) => ({
      title: name,
      url: id ? `${url}#${id}` : url,
      anchor: id ? { element, id } : undefined,
      excerpt,
      weighted_locations: [{ balanced_score: 0 }, { balanced_score: score }],
    })),
  };
}

const SITE = "https://example.org/rinx/v1/";
const SUBPROCESS = pageOf("/rinx/v1/library/subprocess.html", "subprocess", [
  ["subprocess", undefined, undefined, 1],
  ["Popen objects", "h2", "popen-objects", 9],
  ["subprocess.Popen", "dt", "py:class:subprocess.Popen", 2],
  ["subprocess.run", "dt", "py:function:subprocess.run", 3],
]);

test("hasTypedWord knows a word from a much shorter one it starts with", () => {
  const finds = (typed, ...marks) => {
    const excerpt = marks.map((mark) => `a <mark>${mark}</mark> b`).join(" ");
    return search.hasTypedWord(pageOf("/a.html", "A", [], excerpt), search.readQuery(typed));
  };

  // Shortened to what says nothing
  assert.equal(finds("qqqq", "q,"), false);
  assert.equal(finds("qqqq", "(-qq),"), false);
  assert.equal(finds("qq", "q"), false);
  assert.equal(finds("xyz", "x:"), false);
  assert.equal(finds("vinegary", "V", "/V"), false);
  assert.equal(finds("therefore", "the"), false);
  assert.equal(finds("subprocesses", "sub_delimiters"), false);
  // Another form of the word
  assert.equal(finds("copied", "copy"), true);
  assert.equal(finds("mappings", "map"), true);
  assert.equal(finds("using", "use"), true);
  assert.equal(finds("used", "use"), true);
  assert.equal(finds("tries", "try"), true);
  assert.equal(finds("ids", "id"), true);
  assert.equal(finds("Häuser", "Haus"), true);
  assert.equal(finds("cafe", "Café"), true);
  // The first word of a compound, or a word inside one
  assert.equal(finds("Dateisystem", "Datei"), true);
  assert.equal(finds("filesystems", "file:"), true);
  assert.equal(finds("diagram", "```{entity-diagram}"), true);
  assert.equal(finds("map", "HashMap"), true);
  assert.equal(finds("__init__", "init"), true);
  // One letter, as it was typed
  assert.equal(finds("C", "C"), true);
});

test("hasTypedWord knows a word written with punctuation inside", () => {
  const finds = (typed, mark) =>
    search.hasTypedWord(pageOf("/a.html", "A", [], `<mark>${mark}</mark>`), search.readQuery(typed));

  assert.equal(finds("ifbuilder", "`if-builder`,"), true);
  assert.equal(finds("io", "I/O"), true);
  assert.equal(finds("pymodule", "py:module"), true);
});

test("hasTypedWord does not judge a query of underscores", () => {
  const page = pageOf("/a.html", "A", [], "<mark>_()</mark>");

  assert.equal(search.hasTypedWord(page, search.readQuery("_")), true);
  assert.equal(search.hasTypedWord(page, search.readQuery("__")), true);
});

test("hasTypedWord knows a word of the title or an image's text, which has no mark", () => {
  // Given
  const page = pageOf("/a.html", "Analytics", [], "nothing marked");
  page.meta.image_alt = "Most of them on Thursday";
  page.meta.image = "qqqq.svg";
  const finds = (typed) => search.hasTypedWord(page, search.readQuery(typed));

  // When / Then — an image's file name says nothing, nor do two words together
  assert.equal(finds("analytics"), true);
  assert.equal(finds("thursday"), true);
  assert.equal(finds("qqqq"), false);
  assert.equal(finds("mthe"), false);
});

test("hasTypedWord needs one word of several, in any part of the page", () => {
  // Given
  const page = pageOf("/a.html", "A", [["A"], ["B", "h2", "b"]], "<mark>q</mark>");
  const query = search.readQuery("qqqq json");

  // When / Then
  assert.equal(search.hasTypedWord(page, query), false);
  page.sub_results[1].excerpt = "<mark>JSON</mark>";
  assert.equal(search.hasTypedWord(page, query), true);
});

test("hasTypedWord does not judge a script whose words a few characters make", () => {
  const page = pageOf("/a.html", "A", [], "<mark>東京</mark> <mark>كتاب</mark>");

  assert.equal(search.hasTypedWord(page, search.readQuery("東京都庁舎展望室")), true);
  assert.equal(search.hasTypedWord(page, search.readQuery("والكتاب")), true);
});

test("pickPart prefers a part named by a word, then the best score", () => {
  // Given
  const cases = [
    ["Popen", "subprocess.Popen"],
    ["popen", "subprocess.Popen"],
    ["subprocess.run timeout", "subprocess.run"],
    ["timeout of run()", "subprocess.run"],
    ["start a process", "Popen objects"],
  ];

  // When / Then
  for (const [typed, expected] of cases) {
    const part = search.pickPart(SUBPROCESS.sub_results, search.readQuery(typed));
    assert.equal(part.title, expected, typed);
  }
});

test("pickPart takes a part without a title", () => {
  // Given a page with text before its first heading, or with no heading
  const { sub_results: parts } = pageOf("/rinx/v1/a.html", undefined, [
    [undefined, undefined, undefined, 3],
    ["Later", "h2", "later", 1],
  ]);

  // When / Then
  assert.equal(search.pickPart(parts, search.readQuery("words")), parts[0]);
  assert.equal(search.pickPart(parts, search.readQuery("later")), parts[1]);
});

test("excerptPieces keeps everything but Pagefind's marks as text", () => {
  // Given
  const excerpt = "a &lt;img onerror=x&gt; <mark>b &lt;c&gt;</mark>&lt;mark&gt;d <i>";

  // When
  const pieces = search.excerptPieces(excerpt);

  // Then
  assert.deepEqual(pieces, [
    { text: "a <img onerror=x> ", isMatch: false },
    { text: "b <c>", isMatch: true },
    { text: "<mark>d <i>", isMatch: false },
  ]);
});

test("fullTextRow shows an object by its name and links to it", () => {
  // Given / When
  const row = search.fullTextRow(SUBPROCESS, search.readQuery("Popen"), SITE);

  // Then
  assert.equal(row.href, "/rinx/v1/library/subprocess.html#py:class:subprocess.Popen");
  assert.equal(row.name, "subprocess.Popen");
  assert.equal(row.isCode, true);
  assert.equal(row.where, "subprocess");
  assert.equal(row.place, "library/subprocess.html\npy:class:subprocess.Popen");
  assert.deepEqual(row.excerpt.at(-1), { text: "excerpt", isMatch: true });
});

test("fullTextRow takes the heading with the page's title for the page", () => {
  // Given
  const cases = [
    pageOf("/rinx/v1/a%20b.html", "Sorting", [["Sorting", "h1", "sorting", 3]]),
    pageOf("/rinx/v1/a%20b.html", "Sorting", [["Sorting", undefined, undefined, 3]]),
    pageOf("/rinx/v1/a%20b.html", "Sorting", []),
  ];

  // When / Then
  for (const page of cases) {
    const row = search.fullTextRow(page, search.readQuery("list"), SITE);
    assert.equal(row.href, "/rinx/v1/a%20b.html");
    assert.equal(row.name, "Sorting");
    assert.equal(row.isCode, false);
    assert.equal(row.where, "a b.html");
    assert.equal(row.place, "a b.html\n");
  }
});

test("fullTextRow shows the path of a page without a title", () => {
  // Given
  const url = "/rinx/v1/100%25.html";
  const cases = [
    [undefined, undefined, undefined, 1],
    [undefined, "dt", "nameless", 1],
  ];

  // When / Then
  for (const part of cases) {
    const row = search.fullTextRow(pageOf(url, undefined, [part]), search.readQuery("x"), SITE);
    assert.equal(row.name, "100%.html");
  }
});

test("fullTextRow takes only the page's own heading for the page, and only an object for code", () => {
  // Given a section with the title of its page, and an object with that name
  const cases = [
    ["Sorting", "h2", "sorting-1", false],
    ["Sorting", "dt", "py:function:Sorting", true],
    ["Another part", "h1", "another-part", false],
  ];

  // When / Then
  for (const [title, tag, id, isCode] of cases) {
    const page = pageOf("/rinx/v1/a.html", "Sorting", [[title, tag, id, 3]]);
    const row = search.fullTextRow(page, search.readQuery("list"), SITE);
    assert.equal(row.href, `/rinx/v1/a.html#${id}`);
    assert.equal(row.place, `a.html\n${id}`);
    assert.deepEqual([row.name, row.where, row.isCode], [title, "Sorting", isCode]);
  }
});

test("a name and a full-text result of one place agree on it", () => {
  // Given
  const index = indexOf(
    [["subprocess.Popen", FUNCTION, 0, "py:class:subprocess.Popen"]],
    [["library/subprocess.html", "subprocess"]],
  );

  // When
  const [{ entry }] = search.findMatches(index, search.readQuery("Popen"));
  const row = search.fullTextRow(SUBPROCESS, search.readQuery("Popen"), SITE);

  // Then
  assert.equal(entry.place, row.place);
});

test("arrange puts the full text between the names and shows a place once", () => {
  // Given
  const at = (...places) => places.map((place) => ({ place }));
  const found = { above: at("a", "b"), remaining: at("c", "d", "e"), texts: at("b", "x", "d"), kept: 0 };
  const placesOf = (parts) => search.arrange(parts).map(({ place }) => place).join("");

  // When / Then
  assert.equal(placesOf(found), "abxdce");
  assert.equal(placesOf({ ...found, kept: 4 }), "abcdxe");
  assert.equal(placesOf({ ...found, kept: 1 }), "abxdce");
});

// A stand-in for `import()` of pagefind.js. `answers` maps a query to pages, or
// to a promise of them; `asked` lists what was called. `readEntry` is a
// stand-in for fetching `pagefind-entry.json`.
function pagefindOf(answers) {
  const asked = [];
  const readEntry = async () => "the index";
  const module = {
    destroy: async () => asked.push(["destroy"]),
    options: async (options) => asked.push(["options", options.baseUrl]),
    init: async () => asked.push(["init"]),
    search: async (typed) => {
      asked.push(["search", typed]);
      const pages = await answers[typed];
      return {
        results: pages.map((page) => ({
          data: async () => {
            asked.push(["data", page.meta.title]);
            return page.data ? page.data() : page;
          },
        })),
      };
    },
  };
  return { asked, readEntry, load: async (url) => asked.push(["import", url]) && module };
}

test("fullTextIndex loads Pagefind once, for the site's own root", async () => {
  // Given
  const pagefind = pagefindOf({ json: [SUBPROCESS], csv: [] });
  const fullText = search.fullTextIndex(SITE, pagefind.load, pagefind.readEntry);

  // When
  const [fetchPage] = await fullText.search("json");
  await fullText.search("csv");

  // Then
  assert.equal(await fetchPage(), SUBPROCESS);
  assert.deepEqual(pagefind.asked, [
    ["import", `${SITE}_search/pagefind.js`],
    ["destroy"],
    ["options", "/rinx/v1/"],
    ["init"],
    ["search", "json"],
    ["search", "csv"],
    ["data", "subprocess"],
  ]);
});

test("fullTextIndex says that it failed, and tries again when loaded again", async () => {
  // Given
  let isBroken = true;
  let changes = 0;
  const pagefind = pagefindOf({ json: [SUBPROCESS] });
  const fullText = search.fullTextIndex(SITE, async (url) => {
    if (isBroken) {
      throw new Error("404");
    }
    return pagefind.load(url);
  }, pagefind.readEntry);
  fullText.onChange = () => (changes += 1);

  // When
  const failed = await fullText.search("json");
  const stateAfter = fullText.state;
  isBroken = false;
  const answered = await fullText.search("json");

  // Then
  assert.deepEqual([failed.length, stateAfter, changes], [0, "failed", 1]);
  assert.deepEqual([answered.length, fullText.state], [1, "available"]);
});

test("fullTextIndex fails when a page's text is gone", async () => {
  // Given
  const fullText = search.fullTextIndex(SITE, async () => ({
    destroy: async () => {},
    options: async () => {},
    init: async () => {},
    search: async () => ({ results: [{ data: () => Promise.reject(new Error("404")) }] }),
  }), async () => "the index");

  // When
  const [fetchPage] = await fullText.search("json");

  // Then
  assert.equal(await fetchPage(), null);
  assert.equal(fullText.state, "failed");
});

test("fullTextIndex believes an empty answer only while the site has the same index", async () => {
  // Given a site published anew, or gone, after the search was loaded
  const cases = [
    [async () => "the index", "available"],
    [async () => "another index", "failed"],
    [() => Promise.reject(new Error("404")), "failed"],
  ];

  // When / Then
  for (const [readLater, expected] of cases) {
    let read = async () => "the index";
    const asked = [];
    const pagefind = pagefindOf({ json: [SUBPROCESS], csv: [] });
    const fullText = search.fullTextIndex(SITE, pagefind.load, (url) => {
      asked.push(url);
      return read();
    });
    await fullText.search("json");
    read = readLater;
    assert.equal((await fullText.search("json")).length, 1);
    assert.equal(asked.length, 1);
    assert.deepEqual(await fullText.search("csv"), []);
    assert.equal(fullText.state, expected);
    assert.deepEqual(asked, Array(2).fill(`${SITE}_search/pagefind-entry.json`));
  }
});

test("fullTextIndex forgets the failure of an attempt it has replaced", async () => {
  // Given a first attempt answering after a second one has begun
  const answers = [];
  const answerLater = () => new Promise((resolve, reject) => answers.push({ resolve, reject }));
  const module = {
    destroy: async () => {},
    options: async () => {},
    init: async () => {},
    search: answerLater,
  };
  const fullText = search.fullTextIndex(SITE, async () => module, async () => "the index");
  const first = [fullText.search("a"), fullText.search("b")];
  while (answers.length < 2) {
    await tick();
  }

  // When
  answers[0].reject(new Error("404"));
  await first[0];
  fullText.load();
  answers[1].reject(new Error("404"));
  await first[1];

  // Then
  assert.equal(fullText.state, "available");
});

test("fullTextIndex forgets a loading that was replaced", async () => {
  // Given a first loading that ends after a second one has begun
  const imports = [];
  const importLater = () => new Promise((resolve, reject) => imports.push(reject));
  const fullText = search.fullTextIndex(SITE, importLater, async () => "the index");
  fullText.load();
  fullText.fail();
  fullText.load();

  // When
  imports[0](new Error("404"));
  await tick();

  // Then
  assert.equal(imports.length, 2);
  assert.equal(fullText.state, "available");
});

test("fullTextIndex loads nothing on a page opened from disk", async () => {
  // Given
  const pagefind = pagefindOf({});
  const fullText = search.fullTextIndex("file:///site/", pagefind.load, pagefind.readEntry);

  // When
  fullText.load();

  // Then
  assert.equal(fullText.state, "disk");
  assert.deepEqual(pagefind.asked, []);
});

const tick = () => new Promise((resolve) => setTimeout(resolve, 5));

// A search over one name and the given full-text answers.
function searchOf(answers, { namesInUse = () => 0, index = indexOfNames("json.dumps", "json_malloc") } = {}) {
  const pagefind = pagefindOf(answers);
  const symbols = { state: "ready", index };
  const fullText = search.fullTextIndex(SITE, pagefind.load, pagefind.readEntry);
  const started = { pagefind, symbols, fullText, changed: null };
  started.search = search.createSearch(SITE, symbols, fullText, {
    firstTexts: 2,
    onChange: () => started.changed?.(),
    namesInUse,
  });
  started.settled = () =>
    new Promise((resolve) => {
      started.changed = () => started.search.view().isSearching || resolve();
      started.changed();
    });
  // Until Pagefind was asked for something.
  started.asked = async (call, what) => {
    while (!pagefind.asked.some(([made, of]) => made === call && of === what)) {
      await tick();
    }
  };
  started.names = () => started.search.rows().map((row) => row.name);
  return started;
}

// A page having every word the searches below ask for.
const page = (name, excerpt = "<mark>first dumps json Popen prose second</mark>") =>
  pageOf(`/rinx/v1/${name}.html`, name, [[name, undefined, undefined, 1]], excerpt);

// The same, its text arriving when `answer` is called with the page.
function latePage(name) {
  let answer;
  const text = new Promise((resolve) => (answer = resolve));
  return { ...page(name), data: () => text, answer };
}

test("createSearch shows names at once and the full text after them", async () => {
  // Given
  const started = searchOf({ dumps: [page("a"), page("b"), page("c")] });

  // When
  started.search.ask("dumps");
  const atOnce = started.names();
  await started.settled();

  // Then — only what is shown was fetched, but all is counted
  assert.deepEqual(atOnce, ["json.dumps"]);
  assert.deepEqual(started.names(), ["json.dumps", "a", "b"]);
  assert.equal(started.search.count(), 4);
  await started.search.fetchTexts(9);
  assert.deepEqual(started.names(), ["json.dumps", "a", "b", "c"]);
});

test("createSearch keeps the names a reader is among in front", async () => {
  // Given a query only weak names match, of which the reader chose one
  const started = searchOf({ "json m": [page("a")] }, { namesInUse: () => 1 });

  // When
  started.search.ask("json m");
  await started.settled();

  // Then
  assert.deepEqual(started.names(), ["json_malloc", "a"]);
});

test("createSearch drops the answer to an outdated query", async () => {
  // Given a first query answered only after the second
  let answerFirst;
  const first = new Promise((resolve) => (answerFirst = resolve));
  const started = searchOf({ first, second: [page("b")] });

  // When
  started.search.ask("first");
  await started.asked("search", "first");
  started.search.ask("second");
  answerFirst([page("a")]);
  await tick();
  const early = started.search.view().isSearching;
  await started.settled();

  // Then
  assert.equal(early, true);
  assert.deepEqual(started.names(), ["b"]);
  assert.deepEqual(started.pagefind.asked.filter(([call]) => call === "data"), [["data", "b"]]);
});

test("createSearch drops the texts of an outdated query", async () => {
  // Given a first query whose text arrives while the second is asked
  const late = latePage("a");
  const started = searchOf({ first: [late, page("c"), page("d")], second: [page("b")] });
  started.search.ask("first");
  await started.asked("data", "a");
  const { answer } = started.search;

  // When
  started.search.ask("second");
  late.answer(page("a"));
  await started.settled();

  // Then
  assert.deepEqual(started.names(), ["b"]);
  assert.deepEqual(answer.texts, []);
});

test("createSearch shows the full text all at once", async () => {
  // Given two texts, the second taking longer, below the names
  const late = latePage("b");
  const started = searchOf({ "json m": [page("a"), late, page("c")] });

  // When
  started.search.ask("json m");
  await started.asked("data", "b");
  await tick();
  const meanwhile = started.names();
  late.answer(page("b"));
  await started.settled();

  // Then
  assert.deepEqual(meanwhile, ["json_malloc"]);
  assert.deepEqual(started.names(), ["a", "b", "json_malloc"]);
});

test("createSearch keeps the full text back while the names load", async () => {
  // Given
  const started = searchOf({ dumps: [page("a")] });
  const { symbols } = started;
  const { index } = symbols;
  Object.assign(symbols, { state: "loading", index: null });

  // When
  started.search.ask("dumps");
  while (started.search.answer.isSearching) {
    await tick();
  }
  const [meanwhile, view] = [started.names(), started.search.view()];
  Object.assign(symbols, { state: "ready", index });
  symbols.onChange();

  // Then
  assert.deepEqual(meanwhile, []);
  assert.equal(view.isSearching, true);
  assert.equal(started.search.view().isSearching, false);
  assert.deepEqual(started.names(), ["json.dumps", "a"]);
});

test("createSearch stops searching at once when the full text fails", async () => {
  // Given a query Pagefind has not answered
  const started = searchOf({ dumps: new Promise(() => {}) });
  let changes = 0;
  started.search.ask("dumps");
  await started.asked("search", "dumps");
  started.changed = () => (changes += 1);

  // When
  started.fullText.fail();

  // Then
  assert.equal(started.search.view().isSearching, false);
  assert.equal(changes, 1);
  assert.deepEqual(started.names(), ["json.dumps"]);
});

test("createSearch ends an answer it cannot read as a failure, keeping the names", async () => {
  // Given a page unlike any Pagefind describes
  const started = searchOf({ dumps: [{ ...page("a"), data: async () => ({}) }, page("b"), page("c")] });

  // When
  started.search.ask("dumps");
  await started.settled();

  // Then
  assert.equal(started.fullText.state, "failed");
  assert.deepEqual(started.names(), ["json.dumps"]);
  assert.equal(started.search.count(), 1);
});

test("createSearch asks for no more texts once one is gone", async () => {
  // Given
  const gone = { ...page("b"), data: () => Promise.reject(new Error("404")) };
  const started = searchOf({ dumps: [page("a"), gone, page("c"), page("d")] });

  // When
  started.search.ask("dumps");
  await started.settled();
  await tick();

  // Then
  assert.deepEqual(started.names(), ["json.dumps", "a"]);
  assert.equal(started.search.count(), 2);
  assert.equal(started.fullText.state, "failed");
});

test("createSearch fetches another text for one a name above leads to", async () => {
  // Given a first result leading where the name does
  const index = indexOf(
    [["subprocess.Popen", FUNCTION, 0, "py:class:subprocess.Popen"]],
    [["library/subprocess.html", "subprocess"]],
  );
  const started = searchOf({ Popen: [SUBPROCESS, page("a"), page("b"), page("c")] }, { index });

  // When
  started.search.ask("Popen");
  await started.settled();

  // Then
  assert.deepEqual(started.names(), ["subprocess.Popen", "a", "b"]);
});

test("fetchTexts loses nothing when asked again before it is done", async () => {
  // Given
  const late = latePage("c");
  const started = searchOf({ dumps: [page("a"), page("b"), late, page("d"), page("e"), page("f")] });
  started.search.ask("dumps");
  await started.settled();

  // When
  const calls = [started.search.fetchTexts(4), started.search.fetchTexts(4)];
  await started.asked("data", "c");
  late.answer(page("c"));
  await Promise.all(calls);
  const [names, count] = [started.names(), started.search.count()];
  await started.search.fetchTexts(9);

  // Then
  assert.deepEqual(names, ["json.dumps", "a", "b", "c", "d"]);
  assert.equal(count, 7);
  assert.deepEqual(started.names(), ["json.dumps", "a", "b", "c", "d", "e", "f"]);
});

test("createSearch never asks Pagefind for a query without a word", async () => {
  // Given
  const started = searchOf({});

  // When
  for (const typed of ["", "  ", ":=", "\"\"", "()"]) {
    started.search.ask(typed);
    assert.equal(started.search.view().isSearching, false, typed);
  }
  await new Promise((resolve) => setTimeout(resolve, 200));

  // Then
  assert.deepEqual(started.pagefind.asked, []);
});

test("createSearch asks only for the last of several quick queries", async () => {
  // Given
  const started = searchOf({ dum: [], dumps: [page("a")] });

  // When
  started.search.ask("dum");
  started.search.ask("dumps");
  await started.settled();

  // Then
  assert.deepEqual(started.pagefind.asked.filter(([call]) => call === "search"), [["search", "dumps"]]);
});

test("createSearch says about how many while a place may be counted twice", async () => {
  // Given a name a full-text result not fetched yet leads to
  const index = indexOf(
    [["subprocess.Popen", FUNCTION, 0, "py:class:subprocess.Popen"]],
    [["library/subprocess.html", "subprocess"]],
  );
  const started = searchOf({ Popen: [page("a"), page("b"), page("c"), SUBPROCESS] }, { index });
  started.search.ask("Popen");
  await started.settled();

  // When
  const atFirst = started.search.total();
  await started.search.fetchTexts(3);
  const later = started.search.total();
  await started.search.fetchTexts(9);

  // Then — the estimate stays until the number is certain
  assert.deepEqual(atFirst, { count: 5, isExact: false });
  assert.deepEqual(later, { count: 5, isExact: false });
  assert.deepEqual(started.search.total(), { count: 4, isExact: true });
});

test("createSearch finds nothing where Pagefind shortened the word", async () => {
  // Given
  const pages = ["a", "b", "c"].map((name) => page(name, "<mark>v</mark>"));
  const started = searchOf({ vinegary: pages });

  // When
  started.search.ask("vinegary");
  await started.settled();

  // Then — the rest was shortened as well, so it is not fetched
  assert.deepEqual(started.names(), []);
  assert.deepEqual(started.search.total(), { count: 0, isExact: true });
  assert.deepEqual(
    started.pagefind.asked.filter(([call]) => call === "data"),
    [["data", "a"], ["data", "b"]],
  );
});

test("createSearch keeps every page if one of the first has the word", async () => {
  // Given
  const started = searchOf({
    copied: [page("a", "<mark>c</mark>"), page("b", "<mark>copy</mark>"), page("c")],
  });

  // When
  started.search.ask("copied");
  await started.settled();
  await started.search.fetchTexts(9);

  // Then
  assert.deepEqual(started.names(), ["a", "b", "c"]);
});

test("createSearch knows the number at once if no name can be counted twice", async () => {
  // Given a query no name matches
  const started = searchOf({ prose: [page("a"), page("b"), page("c")] });

  // When
  started.search.ask("prose");
  await started.settled();

  // Then
  assert.deepEqual(started.search.total(), { count: 3, isExact: true });
});

test("createSearch estimates anew for a new query", async () => {
  // Given
  const started = searchOf({
    dumps: [page("a"), page("b"), page("c"), page("d")],
    json: [page("a"), page("b"), page("c")],
  });
  started.search.ask("dumps");
  await started.settled();
  started.search.total();

  // When
  started.search.ask("json");
  await started.settled();

  // Then
  assert.deepEqual(started.search.total(), { count: 5, isExact: false });
});

test("createSearch is not certain of a number while the full text is searched", async () => {
  // Given
  const started = searchOf({ dumps: [page("a")] });

  // When
  started.search.ask("dumps");
  const atOnce = started.search.total();
  await started.settled();

  // Then
  assert.deepEqual(atOnce, { count: 1, isExact: false });
  assert.deepEqual(started.search.total(), { count: 2, isExact: true });
});

test("createSearch is not certain of a number while the names are loading", async () => {
  // Given texts all there, but no names yet
  const started = searchOf({ dumps: [page("a"), page("b"), page("c")] }, { index: null });
  started.symbols.state = "loading";

  // When
  started.search.ask("dumps");
  while (started.pagefind.asked.filter(([call]) => call === "data").length < 2) {
    await tick();
  }
  await tick();

  // Then
  assert.equal(started.search.view().isSearching, true);
  assert.equal(started.search.total().isExact, false);
});

test("moreText says how many are left only once that is certain", () => {
  // Given / When / Then
  assert.equal(search.moreText({ count: 30, isExact: true }, 20), "Show more (10 left)");
  assert.equal(search.moreText({ count: 30, isExact: false }, 20), "Show more");
});

test("statusText tells every state apart", () => {
  // Given
  const empty = search.readQuery("");
  const query = search.readQuery("json");
  const both = { names: "ready", hasFullText: true, isSearching: false, isExact: true };
  const namesOnly = { ...both, hasFullText: false };
  const cases = [
    [{ ...namesOnly, names: "failed" }, empty, 0, /could not be loaded/],
    [{ ...namesOnly, names: "unsupported" }, query, 0, /does not fit/],
    [{ ...both, names: "failed" }, query, 3, /^3 results$/],
    [both, empty, 0, /^Type a name or some words\.$/],
    [namesOnly, empty, 0, /^Type a name or a title\.$/],
    [{ ...both, isSearching: true }, query, 3, /^Searching…$/],
    [{ ...both, isSearching: true }, empty, 0, /^Type a name/],
    [both, query, 0, /^Nothing matches “json”\.$/],
    [namesOnly, query, 0, /^No name or title matches “json”\.$/],
    [both, query, 1, /^1 result$/],
    [both, query, 12, /^12 results$/],
    [{ ...both, isExact: false }, query, 12, /^About 12 results$/],
    [{ ...both, isExact: false }, query, 1, /^About 1 result$/],
  ];

  // When / Then
  for (const [view, asked, count, expected] of cases) {
    assert.match(search.statusText(view, asked, count), expected);
  }
});

test("noteText says what is not searched, and why", () => {
  // Given / When / Then
  assert.equal(search.noteText("ready", "available"), "");
  assert.match(search.noteText("ready", "disk"), /Only names and titles .* needs a web server/);
  assert.match(search.noteText("ready", "failed"), /Only names and titles .* could not be loaded\. Reload/);
  assert.match(search.noteText("failed", "available"), /Only the full text/);
  assert.equal(search.noteText("failed", "disk"), "");
});

test("placeholderText promises only what is searched", () => {
  // Given / When / Then
  assert.equal(search.placeholderText("available"), "Search the documentation");
  assert.equal(search.placeholderText("disk"), "Search names and titles");
  assert.equal(search.placeholderText("failed"), "Search names and titles");
});

test("asksForSearch knows Ctrl+K, Cmd+K and the slash", () => {
  // Given
  const body = { tagName: "BODY" };
  const field = { tagName: "INPUT", type: "text" };
  const key = (name, more = {}) => ({
    key: name, code: "", ctrlKey: false, metaKey: false, altKey: false, shiftKey: false, ...more,
  });
  const cases = [
    [key("k", { ctrlKey: true }), field, true],
    [key("K", { metaKey: true }), body, true],
    [key("л", { ctrlKey: true, code: "KeyK" }), body, true],
    [key("t", { ctrlKey: true, code: "KeyK" }), body, false],
    [key("K", { ctrlKey: true, shiftKey: true }), body, false],
    [key("k", { ctrlKey: true, altKey: true }), body, false],
    [key("k", { ctrlKey: true, metaKey: true }), body, false],
    [key("k"), body, false],
    [key("/"), body, true],
    [key("/", { shiftKey: true }), body, true],
    [key("/", { ctrlKey: true }), body, false],
    [key("/", { altKey: true }), body, false],
    [key("/"), field, false],
  ];

  // When / Then
  for (const [event, target, expected] of cases) {
    assert.equal(search.asksForSearch(event, target), expected, JSON.stringify([event, target]));
  }
});

test("isTypedInto tells fields for text from other controls", () => {
  // Given / When / Then
  assert.equal(search.isTypedInto({ tagName: "TEXTAREA" }), true);
  assert.equal(search.isTypedInto({ tagName: "SELECT" }), true);
  assert.equal(search.isTypedInto({ tagName: "INPUT", type: "search" }), true);
  assert.equal(search.isTypedInto({ tagName: "INPUT", type: "checkbox" }), false);
  assert.equal(search.isTypedInto({ tagName: "DIV", isContentEditable: true }), true);
  assert.equal(search.isTypedInto({ tagName: "A" }), false);
  assert.equal(search.isTypedInto({}), false);
});

test("shortcutLabel names the key of the reader's system", () => {
  // Given / When / Then
  assert.equal(search.shortcutLabel("MacIntel"), "⌘K");
  assert.equal(search.shortcutLabel("Linux x86_64"), "Ctrl K");
});

test("movedTo wraps around the list and ignores other keys", () => {
  // Given / When / Then
  assert.equal(search.movedTo("ArrowDown", 0, 3), 1);
  assert.equal(search.movedTo("ArrowDown", 2, 3), 0);
  assert.equal(search.movedTo("ArrowUp", 0, 3), 2);
  assert.equal(search.movedTo("Home", 2, 3), 0);
  assert.equal(search.movedTo("End", 0, 3), 2);
  assert.equal(search.movedTo("a", 1, 3), null);
  assert.equal(search.movedTo("ArrowDown", -1, 3), 0);
  assert.equal(search.movedTo("ArrowUp", -1, 3), 2);
});

test("isOnMovedRow knows a click on a row the reader had not pointed at", () => {
  // Given
  const cases = [
    [1, "a.html", "all.html", true],
    [1, "a.html", "a.html", false],
    [1, "a.html", null, false],
    [0, "a.html", "all.html", false],
  ];

  // When / Then
  for (const [detail, href, pointedAt, expected] of cases) {
    assert.equal(search.isOnMovedRow({ detail }, href, pointedAt), expected);
  }
});

test("claimPage lets the script start once on a page", () => {
  // Given a page whose template and whose body both load the script
  const page = {};

  // When / Then
  assert.equal(search.claimPage(page), true);
  assert.equal(search.claimPage(page), false);
  assert.equal(search.claimPage({}), true);
});
