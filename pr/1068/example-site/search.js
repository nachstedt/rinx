// The search of rinx's default template: a dialog on every page and the whole
// list of results on `search.html`.
//
// Two things are searched, and shown as one list. The names and titles are in
// `search_symbols.js`, a file the build writes at the site root. Its format, the
// classes a match falls into and the order of the results are
// docs/decisions/053-search.md. The file is loaded by a `<script>` element,
// since that also works on a page opened from disk. The full text is searched
// by Pagefind, whose files are in `_search/` and need a web server.
//
// Everything is inside one function because a page's classic scripts share a
// single scope, where `start` would replace version_switcher.js's. The
// functions above "The page" are pure and tested by search.test.js under
// `node --test`; those below touch the document.
"use strict";

(function () {
  const INDEX_VERSION = 1;

  // How well an entry matches a query, best first.
  const FULL_NAME = 0;
  const FULL_NAME_IGNORING_CASE = 1;
  const LAST_COMPONENTS = 2;
  const WHOLE_TITLE = 3;
  const LAST_COMPONENTS_IGNORING_CASE = 4;
  const NAME_PREFIX = 5;
  const TITLE_PREFIX = 6;
  const WORDS = 7;
  const INSIDE = 8;
  const NO_MATCH = 9;

  // Up to this class an entry is what was asked for, not merely like it.
  const LAST_STRONG = LAST_COMPONENTS_IGNORING_CASE;
  // How many names may stand above the results of a full-text search.
  const MOST_ABOVE = 5;

  // How long a reader pauses before the full text is searched.
  const TYPING_DELAY_MS = 100;

  // A name with its components (`os`, `path`, `join`) separated by dots,
  // however the text separated them.
  function dotted(text) {
    return text.split(/::|[.\s]+/).filter(Boolean).join(".");
  }

  // The words of a text: runs of letters, digits, combining marks and `_`.
  function wordsOf(text) {
    return text.split(/[^\p{L}\p{N}\p{M}_]+/u).filter(Boolean);
  }

  // A text as titles are compared as a whole: without case and line breaks.
  function plain(text) {
    return text.trim().replace(/\s+/g, " ").toLowerCase();
  }

  // Whether a query is about its symbols, as `C++`, `:=` and `a -> b` are, so
  // that its words alone would find something else. Symbols between two words
  // (`input/output`) and the punctuation of names and prose say nothing.
  function isLiteral(text) {
    if (wordsOf(text).length === 0) {
      return true;
    }
    const symbols = text
      .replace(/::|[\s.,"'“”‘’]+/g, " ")
      // A dash standing alone, as in `json — JSON encoder`.
      .replace(/ \p{Pd}(?= |$)/gu, " ")
      .replace(/([\p{L}\p{N}\p{M}_])[^\p{L}\p{N}\p{M}_ ]+(?=[\p{L}\p{N}\p{M}_])/gu, "$1");
    return /[^\p{L}\p{N}\p{M}_ ]/u.test(symbols);
  }

  // Drops the parentheses of a call, which `operator()` has as its name.
  function withoutCall(text) {
    return /(^|[^\p{L}\p{N}\p{M}_])operator\(\)?$/u.test(text)
      ? text
      : text.replace(/\s*\(\s*\)?$/, "");
  }

  // A text without what surrounds a name in code and prose: `"…"`, `…()`,
  // `@…`, `~…`.
  function bareName(text) {
    const unquoted = text
      .trim()
      .replace(/^["'“”‘’]+|["'“”‘’]+$/g, "")
      .replace(/^[@~]+/, "");
    return withoutCall(unquoted).trim();
  }

  // What was typed, in every form an entry is compared with.
  function readQuery(typed) {
    const text = bareName(typed);
    const literal = isLiteral(text);
    const words = wordsOf(text).map((word) => word.toLowerCase());
    const name = dotted(text);
    const lowerName = name.toLowerCase();
    return {
      text,
      name,
      lowerName,
      nameParts: lowerName.split(/[._-]+/).filter(Boolean),
      isLiteral: literal,
      title: literal ? plain(text) : words.join(" "),
      words,
      isOneWord: !/\s/.test(text),
      isOneCharacter: [...(name || text)].length === 1,
    };
  }

  // The parsed `search_symbols.js` as a list to be searched, or null for a
  // version this script doesn't know. Pages come first, so that a page stands
  // before an equally good entry.
  function prepareIndex(data) {
    if (data.version !== INDEX_VERSION) {
      return null;
    }
    const entries = [];
    const titleCounts = new Map();
    // `kindId` tells kinds apart, which may be labelled alike.
    function add(name, kindId, kind, style, page, anchor, title) {
      const entry = {
        name, title, kind, style, page, anchor,
        // Tells where it leads, as `fullTextRow` does.
        place: `${page.path}\n${anchor}`,
        dotted: "", lowerDotted: "", titleText: "", titleWords: "", titleId: "",
      };
      if (style === "name") {
        entry.dotted = dotted(name);
        entry.lowerDotted = entry.dotted.toLowerCase();
      }
      const heading = style === "title" ? name : title;
      if (heading) {
        entry.titleText = plain(heading);
        entry.titleWords = wordsOf(heading).join(" ").toLowerCase();
        entry.titleId = `${kindId}\n${entry.titleText}`;
        titleCounts.set(entry.titleId, (titleCounts.get(entry.titleId) || 0) + 1);
      }
      entries.push(entry);
    }
    const pages = data.pages.map(([path, title]) => ({ path, title }));
    for (const page of pages) {
      // None if it is there for its objects only, as with `:no-search:`.
      if (page.title) {
        add(page.title, -1, "page", "title", page, "", undefined);
      }
    }
    for (const [name, kind, page, anchor, title] of data.entries) {
      const [label, style] = data.kinds[kind];
      add(name, kind, label, style, pages[page], anchor, title);
    }
    return { entries, titleCounts };
  }

  // Whether every word starts a part of the name, in the order of the words.
  function startPartsInOrder(words, lowerName) {
    let next = 0;
    for (const part of lowerName.split(/[._-]+/)) {
      if (next < words.length && part.startsWith(words[next])) {
        next += 1;
      }
    }
    return words.length > 0 && next === words.length;
  }

  function nameClass(entry, query) {
    if (!query.name || !entry.dotted) {
      return NO_MATCH;
    }
    if (entry.dotted === query.name) {
      return FULL_NAME;
    }
    if (entry.lowerDotted === query.lowerName) {
      return FULL_NAME_IGNORING_CASE;
    }
    if (entry.dotted.endsWith("." + query.name)) {
      return LAST_COMPONENTS;
    }
    if (!entry.lowerDotted.includes(query.lowerName)) {
      return startPartsInOrder(query.nameParts, entry.lowerDotted) ? WORDS : NO_MATCH;
    }
    if (entry.lowerDotted.endsWith("." + query.lowerName)) {
      return LAST_COMPONENTS_IGNORING_CASE;
    }
    if (
      entry.lowerDotted.startsWith(query.lowerName) ||
      entry.lowerDotted.includes("." + query.lowerName)
    ) {
      return NAME_PREFIX;
    }
    return startPartsInOrder(query.nameParts, entry.lowerDotted) ? WORDS : INSIDE;
  }

  // A literal query is looked for in a title as it is written, any other by
  // its words, whatever stands between them.
  function titleClass(entry, query, titleCounts) {
    if (!entry.titleText || !query.title) {
      return NO_MATCH;
    }
    const title = query.isLiteral ? entry.titleText : entry.titleWords;
    if (title === query.title) {
      return titleCounts.get(entry.titleId) === 1 ? WHOLE_TITLE : TITLE_PREFIX;
    }
    if (title.startsWith(query.title)) {
      return TITLE_PREFIX;
    }
    if (!query.isLiteral) {
      const words = title.split(" ");
      if (query.words.every((part) => words.some((word) => word.startsWith(part)))) {
        return WORDS;
      }
    }
    return title.includes(query.title) ? INSIDE : NO_MATCH;
  }

  // The class an entry matches in, by its name or by its title.
  function matchClass(entry, query, titleCounts) {
    const best = Math.min(nameClass(entry, query), titleClass(entry, query, titleCounts));
    return query.isOneCharacter && best > LAST_STRONG ? NO_MATCH : best;
  }

  // Every entry matching the query, best first, one for each place in the site.
  function findMatches(index, query) {
    if (!query.text) {
      return [];
    }
    const matches = [];
    for (const entry of index.entries) {
      const rank = matchClass(entry, query, index.titleCounts);
      if (rank !== NO_MATCH) {
        matches.push({ rank, entry });
      }
    }
    // The sort is stable: what is equal stays in the order of the index.
    matches.sort((a, b) => a.rank - b.rank || a.entry.name.length - b.entry.name.length);
    const places = new Set();
    return matches.filter(({ entry: { place } }) => !places.has(place) && places.add(place));
  }

  // The matching entries in the two groups a reader sees: the few that stand
  // above the results of a full-text search, and those below them.
  function searchNames(index, query) {
    const matches = findMatches(index, query);
    const countUpTo = (rank) => matches.filter((match) => match.rank <= rank).length;
    const strong = countUpTo(LAST_STRONG);
    // Without a strong match, a single word is a name still being typed.
    const above = strong === 0 && query.isOneWord ? countUpTo(NAME_PREFIX) : strong;
    const split = Math.min(above, MOST_ABOVE);
    const entries = matches.map((match) => match.entry);
    return { above: entries.slice(0, split), remaining: entries.slice(split) };
  }

  // The address of a place in the site, `root` leading there from this page.
  function linkTo(root, path, anchor) {
    return (
      root +
      encodeURI(path).replace(/[?#]/g, encodeURIComponent) +
      (anchor ? "#" + encodeURI(anchor) : "")
    );
  }

  // The address of the search page showing the results for what was typed.
  function resultsLink(searchPage, typed) {
    return `${searchPage}?${new URLSearchParams({ q: typed.trim() })}`;
  }

  // The search page's own address, `href`, once `typed` is in its field.
  function withQuery(href, typed) {
    const url = new URL(href);
    if (typed.trim()) {
      url.searchParams.set("q", typed.trim());
    } else {
      url.searchParams.delete("q");
    }
    return url.href;
  }

  // Whether two addresses are of one page, which a server may also deliver
  // without the `index.html` or the `.html`, and whose name may be written with
  // more or fewer characters encoded.
  function isSamePage(href, otherHref) {
    const [page, otherPage] = [href, otherHref].map((address) => {
      const url = new URL(address);
      const path = decoded(url.pathname);
      return url.origin + path.replace(/\/index\.html$/, "/").replace(/\.html$/, "");
    });
    return page === otherPage;
  }

  // What a result shows. The page's title says where an entry is; for a page
  // itself, which has its title as name, and one without a title its path does.
  function resultRow(entry, root) {
    return {
      href: linkTo(root, entry.page.path, entry.anchor),
      name: entry.name,
      isCode: entry.style === "name",
      title: entry.title || "",
      kind: entry.kind,
      where: (entry.anchor && entry.page.title) || entry.page.path,
      excerpt: [],
    };
  }

  // Whether Pagefind can answer a query. It knows words only, and lists every
  // page for a query it finds none in.
  function hasWords(query) {
    return query.words.length > 0;
  }

  // The title Pagefind gives a part of a page: none for the text before the
  // first heading of a page with no title.
  function titleOf(part) {
    return part.title || "";
  }

  // The part of a page a full-text result leads to: the one named by a word of
  // the query, as an object is by its full name, else the one Pagefind scores
  // highest.
  function pickPart(parts, query) {
    const words = query.text.toLowerCase().split(/\s+/).map(bareName).filter(Boolean);
    for (const word of words) {
      const named = parts.find((part) => {
        const name = titleOf(part).toLowerCase();
        return name === word || name.endsWith("." + word);
      });
      if (named) {
        return named;
      }
    }
    const score = (part) =>
      Math.max(0, ...part.weighted_locations.map((location) => location.balanced_score));
    return parts.reduce((best, part) => (score(part) > score(best) ? part : best));
  }

  // The pieces of an excerpt, `{text, isMatch}`. Pagefind marks what it found
  // with `<mark>`, the only markup in it, and escapes the page's own `<` and
  // `>`, but no `&`: a page about HTML showing `&lt;` is quoted with a `<`.
  function excerptPieces(excerpt) {
    return excerpt
      .split(/<mark>(.*?)<\/mark>/s)
      .map((text, position) => ({
        text: text.replaceAll("&lt;", "<").replaceAll("&gt;", ">"),
        isMatch: position % 2 === 1,
      }))
      .filter((piece) => piece.text);
  }

  // Whether a page Pagefind found has a word of the query, not only a much
  // shorter one. Pagefind takes a word no page has for the longest one it starts
  // with, so `qqqq` finds "q". That also finds other forms (`copied`, "copy")
  // and the start of a compound (`filesystems`, "file"), so the first two to
  // four letters are enough, by the length of the word. One word of several is,
  // too.
  //
  // Pagefind marks nothing for a word of the title or of an image's text, and
  // finds `if-builder` as `ifbuilder` too.
  function hasTypedWord(data, query) {
    const folded = (text) => text.normalize("NFD").replace(/\p{M}/gu, "").toLowerCase();
    const marked = [data, ...data.sub_results]
      .flatMap(({ excerpt }) => excerptPieces(excerpt))
      .filter((piece) => piece.isMatch)
      .map((piece) => piece.text);
    const found = [...marked, data.meta.title || "", data.meta.image_alt || ""]
      .flatMap((text) => text.split(/\s+/))
      .map((word) => folded(word).replace(/[^\p{L}\p{N}]+/gu, ""));
    const typed = query.words.flatMap((word) => word.split("_")).filter(Boolean);
    // A lone `_` is a word to Pagefind, as gettext's `_()`.
    return (
      typed.length === 0 ||
      typed.some((word) => {
        // Scripts without case: a character may be a word (Chinese), or a word
        // not start as its other forms do (Arabic).
        if (/\p{Lo}/u.test(word)) {
          return true;
        }
        const letters = [...folded(word)];
        // From five letters on, the ending may be one like "-ing" or "-ies".
        const kept = letters.length < 5 ? letters.length - 1 : Math.ceil(letters.length / 2) - 1;
        const enough = Math.min(4, Math.max(2, kept));
        const start = letters.slice(0, enough).join("");
        return found.some((text) => text.includes(start));
      })
    );
  }

  function decoded(text) {
    try {
      return decodeURIComponent(text);
    } catch {
      return text;
    }
  }

  // What a full-text result shows, from what Pagefind says of the page: the
  // best part of it. `siteUrl` is the address of the site root.
  function fullTextRow(data, query, siteUrl) {
    const pathOf = (href) => decoded(new URL(href, siteUrl).pathname);
    const path = pathOf(data.url).slice(pathOf(siteUrl).length);
    const pageTitle = data.meta.title || path;
    const part = data.sub_results.length > 0 ? pickPart(data.sub_results, query) : data;
    const { anchor } = part;
    // The heading with the page's title is the page, as it is among the names.
    const isPage = !anchor || (anchor.element === "h1" && plain(titleOf(part)) === plain(pageTitle));
    return {
      href: isPage ? data.url : part.url,
      name: isPage ? pageTitle : titleOf(part) || pageTitle,
      // Of the parts, only an object is a `<dt>`.
      isCode: !isPage && anchor.element === "dt",
      title: "",
      kind: "",
      where: isPage ? path : pageTitle,
      excerpt: excerptPieces(part.excerpt),
      place: `${path}\n${isPage ? "" : anchor.id}`,
    };
  }

  // All that was found, in the order it is shown: a few names, the full text,
  // the other names. A place comes once, where it comes first. `kept` is how
  // many names stay in front of the full text because a reader is among them.
  function arrange({ above, remaining, texts, kept }) {
    const between = Math.max(kept - above.length, 0);
    const places = new Set();
    return [
      ...above,
      ...remaining.slice(0, between),
      ...texts,
      ...remaining.slice(between),
    ].filter(({ place }) => !places.has(place) && places.add(place));
  }

  // `text` cut into `{text, isMatch}` pieces, the matching ones being the query
  // as it was typed, else its words with anything between them, else each word.
  function markMatches(text, query) {
    const escape = (part) => part.replace(/[\\^$.*+?()[\]{}|/]/g, "\\$&");
    // As typed, since lower case may be longer: `İ` becomes two characters.
    const words = wordsOf(query.text).map(escape);
    const parts = words.flatMap((word) => word.split("_")).filter(Boolean);
    const whole =
      findRange(text, escape(query.text)) ||
      findRange(text, words.join("[^\\p{L}\\p{N}\\p{M}_]+"));
    const ranges = whole ? [whole] : parts.map((part) => findRange(text, part)).filter(Boolean);
    ranges.sort((a, b) => a.start - b.start);
    const pieces = [];
    let done = 0;
    for (const { start, end } of ranges) {
      if (start >= done) {
        pieces.push({ text: text.slice(done, start), isMatch: false });
        pieces.push({ text: text.slice(start, end), isMatch: true });
        done = end;
      }
    }
    pieces.push({ text: text.slice(done), isMatch: false });
    return pieces.filter((piece) => piece.text);
  }

  // Where `pattern` matches, ignoring case: best as a whole word, then at the
  // start of one, then anywhere. An end of the pattern that is a symbol has no
  // word to be the edge of. Null if nowhere, or for an empty pattern.
  function findRange(text, pattern) {
    if (!pattern) {
      return null;
    }
    // A group rather than a lookbehind, which older browsers can't parse.
    const before = /^[\p{L}\p{N}]/u.test(pattern) ? "(^|[^\\p{L}\\p{N}\\p{M}])" : "()";
    const after = /[\p{L}\p{N}\p{M}]$/u.test(pattern) ? "(?![\\p{L}\\p{N}\\p{M}])" : "";
    for (const [from, to] of [[before, after], [before, ""], ["()", ""]]) {
      const match = new RegExp(`${from}(${pattern})${to}`, "iu").exec(text);
      if (match) {
        const start = match.index + match[1].length;
        return { start, end: start + match[2].length };
      }
    }
    return null;
  }

  // Whether the list of names cannot be used, for good.
  function lacksNames(names) {
    return names === "failed" || names === "unsupported";
  }

  // The button listing more results, `shown` of the `total` being listed.
  function moreText({ count, isExact }, shown) {
    return isExact ? `Show more (${count - shown} left)` : "Show more";
  }

  // The line telling a reader, and a screen reader, how the search went.
  // `names` is the state of the list of names, `hasFullText` whether the full
  // text is searched too, `isSearching` whether more may be found, and
  // `isExact` whether `count` is certain.
  function statusText({ names, hasFullText, isSearching, isExact }, query, count) {
    if (lacksNames(names) && !hasFullText) {
      return names === "failed"
        ? "The search index could not be loaded. Reload the page to try again."
        : "The search index does not fit this page. Reload the page to try again.";
    }
    if (!query.text) {
      return hasFullText ? "Type a name or some words." : "Type a name or a title.";
    }
    if (isSearching) {
      return "Searching…";
    }
    if (count === 0) {
      return hasFullText
        ? `Nothing matches “${query.text}”.`
        : `No name or title matches “${query.text}”.`;
    }
    const number = isExact ? `${count}` : `About ${count}`;
    return `${number} ${count === 1 ? "result" : "results"}`;
  }

  // The line saying what is not searched, and why; empty if all is.
  // `fullText` is "disk" for a page opened without a server.
  function noteText(names, fullText) {
    const hasFullText = fullText === "available";
    if (lacksNames(names)) {
      return hasFullText
        ? "Only the full text is searched: the list of names could not be loaded."
        : "";
    }
    switch (fullText) {
      case "disk":
        return "Only names and titles are searched. The full text needs a web server.";
      case "failed":
        return (
          "Only names and titles are searched: the full text could not be loaded. " +
          "Reload the page to try again."
        );
      default:
        return "";
    }
  }

  function placeholderText(fullText) {
    return fullText === "available" ? "Search the documentation" : "Search names and titles";
  }

  // Whether a key pressed on `target` asks for the search: Ctrl+K or Cmd+K
  // anywhere, "/" only where it wouldn't be typed. "/" may need Shift, as it
  // does on a German keyboard.
  function asksForSearch(event, target) {
    if (event.altKey) {
      return false;
    }
    if (event.ctrlKey || event.metaKey) {
      // By its place on a keyboard whose letters aren't Latin.
      const isK = /^[ -~]$/.test(event.key) ? /^k$/i.test(event.key) : event.code === "KeyK";
      return isK && !event.shiftKey && event.ctrlKey !== event.metaKey;
    }
    return event.key === "/" && !isTypedInto(target);
  }

  function isTypedInto(target) {
    const tag = (target.tagName || "").toLowerCase();
    if (tag === "input") {
      return !/^(button|checkbox|color|file|image|radio|range|reset|submit)$/.test(target.type);
    }
    return tag === "textarea" || tag === "select" || target.isContentEditable === true;
  }

  function shortcutLabel(platform) {
    return /Mac|iPhone|iPad/.test(platform) ? "⌘K" : "Ctrl K";
  }

  // The option a key moves to from `active` in a list of `count`, or null for
  // a key that doesn't move. `active` is -1 while none is chosen.
  function movedTo(key, active, count) {
    switch (key) {
      case "ArrowDown":
        return (active + 1) % count;
      case "ArrowUp":
        return active < 0 ? count - 1 : (active - 1 + count) % count;
      case "Home":
        return 0;
      case "End":
        return count - 1;
      default:
        return null;
    }
  }

  // Pagefind's index, whose files are in `_search/` at the site root: not
  // loaded before the first `load()`, and loaded anew after a failure by the
  // next one. `state` is "available" until it turns out not to be, or `fail()`
  // says so. `onChange` runs when it does. `importModule` is `import()`, and
  // `fetchText` fetches a file past the cache.
  function fullTextIndex(siteUrl, importModule, fetchText) {
    const index = {
      state: new URL(siteUrl).protocol === "file:" ? "disk" : "available",
      onChange: () => {},
      load,
      search,
      fail,
    };
    let loading = null;

    // The file naming the index of each language by a hash of what it holds.
    function fetchEntry() {
      return fetchText(new URL("_search/pagefind-entry.json", siteUrl).href);
    }

    async function start() {
      const [entry, pagefind] = await Promise.all([
        fetchEntry(),
        importModule(new URL("_search/pagefind.js", siteUrl).href),
      ]);
      // What a failed attempt left.
      await pagefind.destroy();
      // It would take the site for one at the root of its host.
      await pagefind.options({ baseUrl: new URL(siteUrl).pathname });
      await pagefind.init();
      return { entry, pagefind };
    }

    function fail() {
      loading = null;
      index.state = "failed";
      index.onChange();
    }

    function load() {
      if (index.state === "disk" || loading) {
        return;
      }
      index.state = "available";
      loading = start();
      const attempt = loading;
      attempt.catch(() => attempt === loading && fail());
    }

    // The results for what was typed, best first, each a function fetching
    // what is to be shown of it. None after a failure.
    async function search(typed) {
      load();
      const attempt = loading;
      try {
        const { entry, pagefind } = await attempt;
        const { results } = await pagefind.search(typed);
        // Pagefind doesn't tell a part of the index that is gone from a word
        // that is nowhere.
        if (results.length === 0 && (await fetchEntry()) !== entry) {
          throw new Error("The site was published anew since the search was loaded.");
        }
        return results.map((result) => async () => {
          try {
            return await result.data();
          } catch {
            // As when the site was published anew.
            if (attempt === loading) {
              fail();
            }
            return null;
          }
        });
      } catch {
        if (attempt === loading) {
          fail();
        }
        return [];
      }
    }

    return index;
  }

  // The search behind both the dialog and the search page: answers what was
  // asked last, first with names, then with full text. `options` are
  // `firstTexts`, how many full-text results to fetch at first; `onChange`,
  // run whenever `answer` changes; and `namesInUse`, how many of the names
  // shown must stay where they are when the full text comes.
  function createSearch(siteUrl, symbols, fullText, options) {
    const search = {
      answer: unanswered(readQuery("")),
      ask,
      fetchTexts: (wanted) => fetchTexts(search.answer, wanted),
      rows,
      count,
      total,
      view,
    };
    let timer = 0;

    function unanswered(query) {
      return {
        query, above: [], remaining: [], texts: [], kept: 0,
        // The full-text results not fetched yet.
        unfetched: [],
        // Done once the last call of `fetchTexts` is.
        fetching: Promise.resolve(),
        isSearching: fullText.state === "available" && hasWords(query),
      };
    }

    function findNames(answer) {
      const { above, remaining } = symbols.index
        ? searchNames(symbols.index, answer.query)
        : { above: [], remaining: [] };
      Object.assign(answer, { above, remaining, estimate: undefined });
    }

    function ask(typed) {
      clearTimeout(timer);
      const answer = unanswered(readQuery(typed));
      search.answer = answer;
      findNames(answer);
      if (answer.isSearching) {
        timer = setTimeout(() => searchTexts(answer, typed), TYPING_DELAY_MS);
      }
      options.onChange();
    }

    async function searchTexts(answer, typed) {
      const found = await fullText.search(typed);
      if (answer !== search.answer) {
        return;
      }
      answer.unfetched = found;
      await fetchTexts(answer, options.firstTexts);
      if (answer === search.answer) {
        answer.isSearching = false;
        answer.kept = options.namesInUse();
        options.onChange();
      }
    }

    // Fetches full-text results until `wanted` are there that no name above
    // them leads to, or there are no more. One call after the other, or two
    // would fetch the same.
    function fetchTexts(answer, wanted) {
      answer.fetching = answer.fetching
        .then(() => fetchMissing(answer, wanted))
        .catch(() => {
          // Pagefind said something unexpected. The names are still good.
          answer.unfetched = [];
          fullText.fail();
        });
      return answer.fetching;
    }

    async function fetchMissing(answer, wanted) {
      const isNew = (row) => !answer.above.some((entry) => entry.place === row.place);
      for (;;) {
        const missing = wanted - answer.texts.filter(isNew).length;
        if (missing <= 0 || answer.unfetched.length === 0) {
          return;
        }
        const batch = answer.unfetched.slice(0, missing);
        const pages = await Promise.all(batch.map((fetchPage) => fetchPage()));
        if (answer !== search.answer) {
          return;
        }
        answer.unfetched = pages.includes(null) ? [] : answer.unfetched.slice(batch.length);
        const found = pages.filter(Boolean);
        // Pagefind shortens a word for all pages alike, so the best ones tell.
        const isFirst = answer.texts.length === 0 && found.length > 0;
        if (isFirst && !found.some((page) => hasTypedWord(page, answer.query))) {
          answer.unfetched = [];
          return;
        }
        answer.texts.push(...found.map((page) => fullTextRow(page, answer.query, siteUrl)));
      }
    }

    // Names come first, so the full text waits for a list still loading.
    function isWaiting() {
      return symbols.state === "loading" || symbols.state === "idle";
    }

    function rows() {
      const { answer } = search;
      return arrange(isWaiting() || answer.isSearching ? { ...answer, texts: [] } : answer);
    }

    function count() {
      return rows().length + search.answer.unfetched.length;
    }

    // The number of results to tell a reader. It is not certain while the
    // search runs. Nor later, as a place found by name and by text is one
    // result, which is only known once its text result has been fetched; until
    // then `count` may be too high. The first such number then
    // stays, or a screen reader would announce each correction.
    function total() {
      const { answer } = search;
      const names = answer.above.length + answer.remaining.length;
      const { isSearching } = view();
      if (!isSearching && (answer.unfetched.length === 0 || names === 0)) {
        return { count: count(), isExact: true };
      }
      if (!isSearching) {
        answer.estimate ??= count();
      }
      return { count: answer.estimate ?? count(), isExact: false };
    }

    // What `statusText` and `noteText` need to know.
    function view() {
      return {
        names: symbols.state,
        fullText: fullText.state,
        hasFullText: fullText.state === "available",
        isSearching: isWaiting() || search.answer.isSearching,
      };
    }

    symbols.onChange = () => {
      findNames(search.answer);
      options.onChange();
    };
    fullText.onChange = () => {
      search.answer.isSearching = false;
      options.onChange();
    };
    return search;
  }

  // ── The page ──────────────────────────────────────────────────────────

  const MOST_IN_DIALOG = 20;
  const MOST_TEXTS_IN_DIALOG = 10;
  const ROWS_AT_ONCE = 20;
  // Safari refuses more than 100 changes of the address in 30 seconds.
  const ADDRESS_DELAY_MS = 400;

  // Creates an element. A string among the children becomes a text node, which
  // is the only way text from the index or the reader gets into the page.
  function element(tag, properties, ...children) {
    const created = document.createElement(tag);
    for (const [name, value] of Object.entries(properties)) {
      if (name in created) {
        created[name] = value;
      } else {
        created.setAttribute(name, value);
      }
    }
    created.append(...children);
    return created;
  }

  function marked(pieces) {
    return pieces.map((piece) => (piece.isMatch ? element("mark", {}, piece.text) : piece.text));
  }

  function markedText(text, query) {
    return marked(markMatches(text, query));
  }

  // The link of one result, in the dialog and on the search page alike.
  function rowLink(row, query, properties) {
    const name = element(
      "span",
      { className: row.isCode ? "search-row-name search-row-code" : "search-row-name" },
      ...markedText(row.name, query),
    );
    const heading = element("span", { className: "search-row-heading" }, name);
    if (row.title) {
      heading.append(
        " ",
        element("span", { className: "search-row-title" }, ...markedText(row.title, query)),
      );
    }
    const link = element("a", { className: "search-row", href: row.href, ...properties }, heading);
    if (row.kind) {
      link.append(" ", element("span", { className: "search-row-kind" }, row.kind));
    }
    link.append(" ", element("span", { className: "search-row-where" }, row.where));
    if (row.excerpt.length > 0) {
      link.append(
        " ",
        element("span", { className: "search-row-excerpt" }, ...marked(row.excerpt)),
      );
    }
    return link;
  }

  // What `arrange` lists as a row: an entry of the index is not one yet.
  function toRow(found, root) {
    return found.href ? found : resultRow(found, root);
  }

  // Sets the lines around a list to what `search` found.
  function showState(search, { input, status, note }) {
    const { names, fullText, ...view } = search.view();
    input.placeholder = placeholderText(fullText);
    const { count, isExact } = search.total();
    const text = statusText({ names, ...view, isExact }, search.answer.query, count);
    // A screen reader may announce a text anew when it is only set again.
    if (status.textContent !== text) {
      status.textContent = text;
    }
    note.textContent = noteText(names, fullText);
    note.hidden = !note.textContent;
  }

  // The index at the site's root: loaded on the first `load()`, and again on
  // the next one after a failure. `onChange` runs whenever `state` changes.
  function symbolIndex(root) {
    const symbols = { state: "idle", index: null, onChange: () => {}, load };
    function become(state) {
      symbols.state = state;
      symbols.onChange();
    }
    function load() {
      if (symbols.state !== "idle" && symbols.state !== "failed") {
        return;
      }
      let data = null;
      window.rinxSearchSymbols = (written) => {
        data = written;
      };
      const script = element("script", { src: root + "search_symbols.js" });
      script.addEventListener("error", () => {
        script.remove();
        become("failed");
      });
      script.addEventListener("load", () => {
        script.remove();
        try {
          symbols.index = prepareIndex(data);
        } catch {
          become("failed");
          return;
        }
        become(symbols.index ? "ready" : "unsupported");
      });
      become("loading");
      document.head.append(script);
    }
    return symbols;
  }

  // Whether a click is on a row that came under a resting pointer after the
  // reader had pointed at another, the one leading to `pointedAt`. A click by
  // key or by a screen reader has no pointer, and a `detail` of 0.
  function isOnMovedRow(event, href, pointedAt) {
    return event.detail > 0 && pointedAt !== null && href !== pointedAt;
  }

  // Builds the dialog and returns the function opening it.
  function createDialog(root, searchPage, symbols, fullText) {
    const input = element("input", {
      type: "text",
      className: "search-input",
      autocomplete: "off",
      autocapitalize: "off",
      spellcheck: false,
      enterKeyHint: "go",
      role: "combobox",
      "aria-label": "Search",
      "aria-autocomplete": "list",
      // Ids made by rinx have no underscore.
      "aria-controls": "rinx_search_options",
      "aria-expanded": "false",
      "aria-describedby": "rinx_search_note",
    });
    const close = element(
      "button",
      { type: "button", className: "search-close", "aria-label": "Close search" },
      "×",
    );
    const status = element("p", { className: "search-status", role: "status" });
    const note = element("p", { id: "rinx_search_note", className: "search-note", hidden: true });
    const list = element("div", {
      id: "rinx_search_options",
      className: "search-options",
      role: "listbox",
      // Or Tab stops at it where it scrolls, and no key works there.
      tabIndex: -1,
      "aria-label": "Results",
    });
    const dialog = element(
      "dialog",
      { className: "search-dialog", "aria-label": "Search" },
      element("div", { className: "search-field" }, input, close),
      status,
      note,
      list,
    );
    let active = -1;
    // Whether the reader chose the active row, by key or pointer.
    let isChosen = false;
    // Where the row leads that the pointer moved over; null once the reader
    // has typed, used a key or scrolled since.
    let pointedAt = null;

    function activate(position) {
      const options = list.children;
      list.querySelector("[aria-selected=true]")?.setAttribute("aria-selected", "false");
      active = position;
      if (options[active]) {
        options[active].setAttribute("aria-selected", "true");
        input.setAttribute("aria-activedescendant", options[active].id);
      } else {
        input.removeAttribute("aria-activedescendant");
      }
    }

    const search = createSearch(new URL(root, window.location.href).href, symbols, fullText, {
      firstTexts: MOST_TEXTS_IN_DIALOG,
      onChange: draw,
      namesInUse: () => {
        const shown = list.children.length - 1;
        const isAmongLower = active >= search.answer.above.length && active < shown;
        return isChosen && isAmongLower ? shown : 0;
      },
    });

    function draw() {
      const { answer } = search;
      const { isSearching } = search.view();
      const chosen = isChosen && list.children[active]?.href;
      const { scrollTop } = list;
      // Names kept in front of the full text don't take its place.
      const most = MOST_IN_DIALOG + (answer.kept > 0 ? answer.texts.length : 0);
      const options = search
        .rows()
        .slice(0, most)
        .map((found) => rowLink(toRow(found, root), answer.query, {}));
      const count = options.length;
      if (count > 0 || (isSearching && answer.query.text)) {
        options.push(
          element(
            "a",
            { className: "search-row search-all", href: resultsLink(searchPage, input.value) },
            `All results for “${input.value.trim()}”`,
          ),
        );
      }
      options.forEach((option, position) => {
        option.id = `rinx_search_option_${position}`;
        option.tabIndex = -1;
        option.setAttribute("role", "option");
        option.setAttribute("aria-selected", "false");
      });
      list.replaceChildren(...options);
      input.setAttribute("aria-expanded", String(options.length > 0));
      showState(search, { input, status, note });
      const position = chosen ? options.findIndex((option) => option.href === chosen) : -1;
      if (position >= 0) {
        list.scrollTop = scrollTop;
        activate(position);
        options[position].scrollIntoView({ block: "nearest" });
        return;
      }
      // While better ones may still come before the first, none is active.
      isChosen = false;
      activate(count > 0 && (answer.above.length > 0 || !isSearching) ? 0 : -1);
    }

    function ask() {
      isChosen = false;
      pointedAt = null;
      list.scrollTop = 0;
      search.ask(input.value);
    }

    input.addEventListener("input", ask);
    input.addEventListener("keydown", (event) => {
      // While an input method composes, its keys choose among its own
      // suggestions. Safari ends the composition before the Enter ending it,
      // which it then marks by the key code 229.
      if (event.isComposing || event.keyCode === 229 || list.children.length === 0) {
        return;
      }
      if (event.key === "Enter") {
        event.preventDefault();
        // A click by the reader's own keys: with Ctrl or Cmd, the browser
        // opens the link where it opens any link clicked so.
        const { ctrlKey, metaKey, shiftKey } = event;
        // Without an active row, the last one, leading to all results.
        (list.children[active] || list.lastElementChild).dispatchEvent(
          new MouseEvent("click", { bubbles: true, cancelable: true, ctrlKey, metaKey, shiftKey }),
        );
        return;
      }
      if (event.ctrlKey || event.metaKey || event.altKey || event.shiftKey) {
        return;
      }
      const position = movedTo(event.key, active, list.children.length);
      if (position !== null) {
        event.preventDefault();
        isChosen = true;
        pointedAt = null;
        activate(position);
        list.children[active].scrollIntoView({ block: "nearest" });
      }
    });
    // Not on "mouseover", which also fires when the list scrolls below a
    // pointer at rest.
    list.addEventListener("mousemove", (event) => {
      const position = [...list.children].indexOf(event.target.closest("[role=option]"));
      if (position >= 0) {
        isChosen = true;
        pointedAt = list.children[position].href;
        if (position !== active) {
          activate(position);
        }
      }
    });
    list.addEventListener("wheel", () => (pointedAt = null), { passive: true });
    // The focus stays in the field, for the keys after a click.
    list.addEventListener("mousedown", (event) => event.preventDefault());
    list.addEventListener("click", (event) => {
      const option = event.target.closest("[role=option]");
      if (option && isOnMovedRow(event, option.href, pointedAt)) {
        event.preventDefault();
        // The reader now sees which row it is, and may click again.
        pointedAt = option.href;
        isChosen = true;
        activate([...list.children].indexOf(option));
        return;
      }
      if (!option || event.ctrlKey || event.metaKey || event.shiftKey || event.altKey) {
        return;
      }
      dialog.close();
      if (isSamePage(option.href, window.location.href)) {
        event.preventDefault();
        // Unlike setting `location.hash`, this also jumps to an anchor the
        // address already has.
        window.location.assign(option.hash || "#");
      }
    });
    close.addEventListener("click", () => dialog.close());
    // Only the backdrop is the dialog itself. The press counts too, or
    // selecting text and letting go outside would close it.
    let pressed = null;
    dialog.addEventListener("pointerdown", (event) => {
      pressed = event.target;
    });
    dialog.addEventListener("click", (event) => {
      if (event.target === dialog && pressed === dialog) {
        dialog.close();
      }
    });
    document.body.append(dialog);

    return () => {
      if (!dialog.open) {
        dialog.showModal();
        symbols.load();
        fullText.load();
        ask();
      }
      input.focus();
      input.select();
    };
  }

  // Fills the search page and returns the function moving to its field.
  function fillSearchPage(container, root, symbols, fullText) {
    const input = element("input", {
      type: "search",
      name: "q",
      className: "search-input",
      autocomplete: "off",
      autocapitalize: "off",
      spellcheck: false,
      "aria-label": "Search",
      "aria-describedby": "rinx_search_note",
    });
    const form = element("form", { role: "search", className: "search-field" }, input);
    const status = element("p", { className: "search-status", role: "status" });
    const note = element("p", { id: "rinx_search_note", className: "search-note", hidden: true });
    const list = element("ul", { className: "search-list" });
    const more = element("button", { type: "button", className: "search-more", hidden: true });
    let limit = ROWS_AT_ONCE;
    let addressTimer = 0;

    const search = createSearch(new URL(root, window.location.href).href, symbols, fullText, {
      firstTexts: ROWS_AT_ONCE,
      onChange: draw,
      namesInUse: () => {
        const focused = [...list.children].findIndex((item) => item.contains(document.activeElement));
        return focused >= search.answer.above.length ? list.children.length : 0;
      },
    });

    function draw() {
      const focused = list.contains(document.activeElement) && document.activeElement.href;
      const rows = search.rows().slice(0, limit);
      list.replaceChildren(
        ...rows.map((found) =>
          element("li", {}, rowLink(toRow(found, root), search.answer.query, {})),
        ),
      );
      const count = search.count();
      more.hidden = count === rows.length;
      more.textContent = moreText({ count, isExact: search.total().isExact }, rows.length);
      showState(search, { input, status, note });
      if (focused) {
        const link = [...list.querySelectorAll("a")].find(({ href }) => href === focused);
        link?.focus({ preventScroll: true });
      }
    }

    async function showMore() {
      const { answer } = search;
      const shown = list.children.length;
      await search.fetchTexts(shown + ROWS_AT_ONCE);
      if (answer !== search.answer || shown !== list.children.length) {
        return;
      }
      limit = shown + ROWS_AT_ONCE;
      draw();
      list.children[shown]?.querySelector("a").focus();
    }

    function ask() {
      limit = ROWS_AT_ONCE;
      search.ask(input.value);
    }

    function updateAddress() {
      clearTimeout(addressTimer);
      try {
        window.history.replaceState(window.history.state, "", withQuery(window.location.href, input.value));
      } catch {
        // Some browsers refuse it on a page opened from disk; the search
        // doesn't depend on it.
      }
    }

    input.addEventListener("input", () => {
      ask();
      clearTimeout(addressTimer);
      addressTimer = setTimeout(updateAddress, ADDRESS_DELAY_MS);
    });
    form.addEventListener("submit", (event) => {
      event.preventDefault();
      updateAddress();
    });
    // So that Back returns to these results.
    list.addEventListener("click", updateAddress);
    more.addEventListener("click", showMore);

    container.replaceChildren(form, status, note, list, more);
    input.value = new URL(window.location.href).searchParams.get("q") || "";
    symbols.load();
    fullText.load();
    ask();
    if (!input.value) {
      input.focus();
    }
    return () => {
      input.focus();
      input.select();
    };
  }

  function drawButton(container, openSearch) {
    const button = element(
      "button",
      { type: "button", className: "search-button", "aria-keyshortcuts": "Control+K Meta+K /" },
      element("span", {}, "Search"),
      element("kbd", { "aria-hidden": "true" }, shortcutLabel(navigator.platform)),
    );
    button.addEventListener("click", openSearch);
    container.append(button);
    container.hidden = false;
  }

  // Whether this is the first load of the script on the page. The search page
  // loads it itself, for a template that does not, so it may come twice.
  function claimPage(scope) {
    const isFirst = !scope.rinxSearchStarted;
    scope.rinxSearchStarted = true;
    return isFirst;
  }

  // The text of a file as the server has it now.
  async function fetchFresh(url) {
    const response = await fetch(url, { cache: "no-store" });
    if (!response.ok) {
      throw new Error(`${response.status} for ${url}`);
    }
    return response.text();
  }

  function start() {
    const field = document.querySelector(".search[data-root][data-page]");
    const resultsContainer = document.querySelector("[data-search-page]");
    // The search page works without the template's element as well.
    const { root, page } = { ...field?.dataset, ...resultsContainer?.dataset };
    if (!root) {
      return;
    }
    const symbols = symbolIndex(root);
    const siteUrl = new URL(root, window.location.href).href;
    const fullText = fullTextIndex(siteUrl, (url) => import(url), fetchFresh);
    const openSearch = resultsContainer
      ? fillSearchPage(resultsContainer, root, symbols, fullText)
      : createDialog(root, page, symbols, fullText);
    if (field) {
      drawButton(field, openSearch);
    }
    document.addEventListener("keydown", (event) => {
      if (!event.defaultPrevented && asksForSearch(event, event.target)) {
        event.preventDefault();
        openSearch();
      }
    });
  }

  if (typeof module !== "undefined" && module.exports) {
    module.exports = {
      isLiteral,
      readQuery,
      prepareIndex,
      startPartsInOrder,
      matchClass,
      findMatches,
      searchNames,
      linkTo,
      resultsLink,
      withQuery,
      isSamePage,
      resultRow,
      markMatches,
      pickPart,
      excerptPieces,
      hasTypedWord,
      fullTextRow,
      arrange,
      fullTextIndex,
      createSearch,
      statusText,
      moreText,
      noteText,
      placeholderText,
      asksForSearch,
      isTypedInto,
      shortcutLabel,
      movedTo,
      isOnMovedRow,
      claimPage,
    };
  } else if (claimPage(window)) {
    start();
  }
})();
