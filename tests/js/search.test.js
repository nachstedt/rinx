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
  const page = { url: "/rinx/v1/100%25.html", meta: {}, excerpt: "x", sub_results: [] };

  // When / Then
  assert.equal(search.fullTextRow(page, search.readQuery("x"), SITE).name, "100%.html");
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
// to a promise of them; `asked` lists what was called.
function pagefindOf(answers) {
  const asked = [];
  const module = {
    destroy: async () => {},
    options: async (options) => asked.push(["options", options.baseUrl]),
    init: async () => asked.push(["init"]),
    search: async (typed) => {
      asked.push(["search", typed]);
      const pages = await answers[typed];
      return { results: pages.map((page) => ({ data: async () => page })) };
    },
  };
  return { asked, load: async (url) => asked.push(["import", url]) && module };
}

test("fullTextIndex loads Pagefind once, for the site's own root", async () => {
  // Given
  const pagefind = pagefindOf({ json: [SUBPROCESS], csv: [] });
  const fullText = search.fullTextIndex(SITE, pagefind.load);

  // When
  const [fetchPage] = await fullText.search("json");
  await fullText.search("csv");

  // Then
  assert.equal(await fetchPage(), SUBPROCESS);
  assert.deepEqual(pagefind.asked, [
    ["import", `${SITE}_search/pagefind.js`],
    ["options", "/rinx/v1/"],
    ["init"],
    ["search", "json"],
    ["search", "csv"],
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
  });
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
  }));

  // When
  const [fetchPage] = await fullText.search("json");

  // Then
  assert.equal(await fetchPage(), null);
  assert.equal(fullText.state, "failed");
});

test("fullTextIndex loads nothing on a page opened from disk", async () => {
  // Given
  const pagefind = pagefindOf({});
  const fullText = search.fullTextIndex("file:///site/", pagefind.load);

  // When
  fullText.load();

  // Then
  assert.equal(fullText.state, "disk");
  assert.deepEqual(pagefind.asked, []);
});

// A search over one name and the given full-text answers.
function searchOf(answers, { namesInUse = () => 0, index = indexOfNames("json.dumps", "json_malloc") } = {}) {
  const pagefind = pagefindOf(answers);
  const symbols = { state: "ready", index };
  const fullText = search.fullTextIndex(SITE, pagefind.load);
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
  started.names = () => started.search.rows().map((row) => row.name);
  return started;
}

const page = (name) => pageOf(`/rinx/v1/${name}.html`, name, []);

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
  while (!started.pagefind.asked.some(([, typed]) => typed === "first")) {
    await new Promise((resolve) => setTimeout(resolve, 10));
  }
  started.search.ask("second");
  await started.settled();
  answerFirst([page("a")]);
  await new Promise((resolve) => setTimeout(resolve, 10));

  // Then
  assert.deepEqual(started.names(), ["b"]);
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

test("statusText tells every state apart", () => {
  // Given
  const empty = search.readQuery("");
  const query = search.readQuery("json");
  const both = { names: "ready", hasFullText: true, isSearching: false };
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
  assert.match(search.noteText("ready", "failed"), /Only names and titles .* could not be loaded/);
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

test("claimPage lets the script start once on a page", () => {
  // Given a page whose template and whose body both load the script
  const page = {};

  // When / Then
  assert.equal(search.claimPage(page), true);
  assert.equal(search.claimPage(page), false);
  assert.equal(search.claimPage({}), true);
});
