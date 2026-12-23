// The search of rinx's default template: a dialog on every page and the whole
// list of results on `search.html`.
//
// What is searched are the names and titles in `search_symbols.js`, a file the
// build writes at the site root. Its format, the classes a match falls into and
// the order of the results are docs/decisions/053-search.md. The file is loaded
// by a `<script>` element, since that also works on a page opened from disk.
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

  // A name with its components (`os`, `path`, `join`) separated by dots,
  // however the text separated them.
  function dotted(text) {
    return text.split(/::|[.\s]+/).filter(Boolean).join(".");
  }

  // The runs of letters, digits and `_` in a text, in lower case.
  function wordsOf(text) {
    return text.toLowerCase().split(/[^\p{L}\p{N}_]+/u).filter(Boolean);
  }

  // What a title is compared by: its words, or the text itself where it has
  // none, as the glossary term `...` does.
  function titleKey(text) {
    return wordsOf(text).join(" ") || text.trim().toLowerCase();
  }

  // What was typed, without what surrounds a name in code and prose (`"…"`,
  // `…()`, `@…`, `~…`), in every form an entry is compared with.
  function readQuery(typed) {
    const text = typed
      .trim()
      .replace(/^["'“”‘’]+|["'“”‘’]+$/g, "")
      .replace(/^[@~]+/, "")
      .replace(/\s*\(\s*\)?$/, "")
      .trim();
    const name = dotted(text);
    const lowerName = name.toLowerCase();
    return {
      text,
      name,
      lowerName,
      nameParts: lowerName.split(/[._-]+/).filter(Boolean),
      title: titleKey(text),
      words: wordsOf(text),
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
    function add(name, kind, style, page, anchor, title) {
      const entry = {
        name, title, kind, style, page, anchor,
        dotted: "", lowerDotted: "", titleKey: "", titleId: "",
      };
      if (style === "name") {
        entry.dotted = dotted(name);
        entry.lowerDotted = entry.dotted.toLowerCase();
      }
      const heading = style === "title" ? name : title;
      if (heading) {
        entry.titleKey = titleKey(heading);
        entry.titleId = `${kind}\n${entry.titleKey}`;
        titleCounts.set(entry.titleId, (titleCounts.get(entry.titleId) || 0) + 1);
      }
      entries.push(entry);
    }
    const pages = data.pages.map(([path, title]) => ({ path, title }));
    for (const page of pages) {
      add(page.title, "page", "title", page, "", undefined);
    }
    for (const [name, kind, page, anchor, title] of data.entries) {
      const [label, style] = data.kinds[kind];
      add(name, label, style, pages[page], anchor, title);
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

  function titleClass(entry, query, titleCounts) {
    if (!query.title || !entry.titleKey) {
      return NO_MATCH;
    }
    if (entry.titleKey === query.title) {
      return titleCounts.get(entry.titleId) === 1 ? WHOLE_TITLE : TITLE_PREFIX;
    }
    if (entry.titleKey.startsWith(query.title)) {
      return TITLE_PREFIX;
    }
    if (query.words.length > 0) {
      const words = entry.titleKey.split(" ");
      if (query.words.every((asked) => words.some((word) => word.startsWith(asked)))) {
        return WORDS;
      }
    }
    return entry.titleKey.includes(query.title) ? INSIDE : NO_MATCH;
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
    return matches.filter(({ entry }) => {
      const place = `${entry.page.path}\n${entry.anchor}`;
      return !places.has(place) && places.add(place);
    });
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
  // without the `index.html` or the `.html`.
  function isSamePage(href, otherHref) {
    const [page, otherPage] = [href, otherHref].map((address) => {
      const url = new URL(address);
      return url.origin + url.pathname.replace(/\/index\.html$/, "/").replace(/\.html$/, "");
    });
    return page === otherPage;
  }

  // What a result shows. The page's title says where an entry is; for a page
  // itself, which has its title as name, its path does.
  function resultRow(entry, root) {
    return {
      href: linkTo(root, entry.page.path, entry.anchor),
      name: entry.name,
      isCode: entry.style === "name",
      title: entry.title || "",
      kind: entry.kind,
      where: entry.anchor ? entry.page.title : entry.page.path,
    };
  }

  // `text` cut into `{text, isMatch}` pieces, the matching ones being the
  // query as a whole or, where the text doesn't have it, each of its words.
  function markMatches(text, query) {
    const escape = (part) => part.replace(/[\\^$.*+?()[\]{}|/]/g, "\\$&");
    const between = "[^\\p{L}\\p{N}_]+";
    const whole = query.words.map(escape).join(between) || escape(query.text);
    const ranges = [findRange(text, whole)].filter(Boolean);
    if (ranges.length === 0) {
      const words = query.words.flatMap((word) => word.split("_")).filter(Boolean);
      ranges.push(...words.map((word) => findRange(text, escape(word))).filter(Boolean));
    }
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
  // start of one, then anywhere. Null if nowhere, or for an empty pattern.
  function findRange(text, pattern) {
    if (!pattern) {
      return null;
    }
    // A group rather than a lookbehind, which older browsers can't parse.
    const start = "(^|[^\\p{L}\\p{N}])";
    for (const [before, after] of [[start, "(?![\\p{L}\\p{N}])"], [start, ""], ["()", ""]]) {
      const match = new RegExp(`${before}(${pattern})${after}`, "iu").exec(text);
      if (match) {
        const from = match.index + match[1].length;
        return { start: from, end: from + match[2].length };
      }
    }
    return null;
  }

  // The line telling a reader, and a screen reader, how the search went.
  function statusText(state, query, count) {
    switch (state) {
      case "failed":
        return "The search index could not be loaded. Reload the page to try again.";
      case "unsupported":
        return "The search index does not fit this page. Reload the page to try again.";
      default:
    }
    if (!query.text) {
      return "Type a name or a title.";
    }
    if (state !== "ready") {
      return "Loading the search index…";
    }
    if (count === 0) {
      return `No name or title matches “${query.text}”.`;
    }
    return count === 1 ? "1 result" : `${count} results`;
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
  // a key that doesn't move.
  function movedTo(key, active, count) {
    switch (key) {
      case "ArrowDown":
        return (active + 1) % count;
      case "ArrowUp":
        return (active - 1 + count) % count;
      case "Home":
        return 0;
      case "End":
        return count - 1;
      default:
        return null;
    }
  }

  // ── The page ──────────────────────────────────────────────────────────

  const MOST_IN_DIALOG = 20;
  const ROWS_AT_ONCE = 50;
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

  function markedText(text, query) {
    return markMatches(text, query).map((piece) =>
      piece.isMatch ? element("mark", {}, piece.text) : piece.text,
    );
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
    return element(
      "a",
      { className: "search-row", href: row.href, ...properties },
      heading,
      " ",
      element("span", { className: "search-row-kind" }, row.kind),
      " ",
      element("span", { className: "search-row-where" }, row.where),
    );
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

  // All results for a query, in the order they are shown.
  function results(symbols, query) {
    if (!symbols.index) {
      return [];
    }
    const { above, remaining } = searchNames(symbols.index, query);
    return [...above, ...remaining];
  }

  // Builds the dialog and returns the function opening it.
  function createDialog(root, searchPage, symbols) {
    const input = element("input", {
      type: "text",
      className: "search-input",
      placeholder: "Search names and titles",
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
    });
    const close = element(
      "button",
      { type: "button", className: "search-close", "aria-label": "Close search" },
      "×",
    );
    const status = element("p", { className: "search-status", role: "status" });
    const list = element("div", {
      id: "rinx_search_options",
      className: "search-options",
      role: "listbox",
      "aria-label": "Results",
    });
    const dialog = element(
      "dialog",
      { className: "search-dialog", "aria-label": "Search" },
      element("div", { className: "search-field" }, input, close),
      status,
      list,
    );
    let active = 0;

    function activate(position) {
      const options = list.children;
      options[active]?.setAttribute("aria-selected", "false");
      active = position;
      if (options[active]) {
        options[active].setAttribute("aria-selected", "true");
        input.setAttribute("aria-activedescendant", options[active].id);
      } else {
        input.removeAttribute("aria-activedescendant");
      }
    }

    function update() {
      const query = readQuery(input.value);
      const entries = results(symbols, query);
      const options = entries.slice(0, MOST_IN_DIALOG).map((entry) =>
        rowLink(resultRow(entry, root), query, {}),
      );
      if (options.length > 0) {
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
      list.scrollTop = 0;
      input.setAttribute("aria-expanded", String(options.length > 0));
      status.textContent = statusText(symbols.state, query, entries.length);
      activate(0);
    }

    symbols.onChange = update;
    input.addEventListener("input", update);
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
        list.children[active].dispatchEvent(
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
        activate(position);
        list.children[active].scrollIntoView({ block: "nearest" });
      }
    });
    // Not on "mouseover", which also fires when the list scrolls below a
    // pointer at rest.
    list.addEventListener("mousemove", (event) => {
      const position = [...list.children].indexOf(event.target.closest("[role=option]"));
      if (position >= 0 && position !== active) {
        activate(position);
      }
    });
    // The focus stays in the field, for the keys after a click.
    list.addEventListener("mousedown", (event) => event.preventDefault());
    list.addEventListener("click", (event) => {
      const option = event.target.closest("[role=option]");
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
        update();
      }
      input.focus();
      input.select();
    };
  }

  // Fills the search page and returns the function moving to its field.
  function fillSearchPage(container, root, symbols) {
    const input = element("input", {
      type: "search",
      name: "q",
      className: "search-input",
      placeholder: "Search names and titles",
      autocomplete: "off",
      autocapitalize: "off",
      spellcheck: false,
      "aria-label": "Search",
    });
    const form = element("form", { role: "search", className: "search-field" }, input);
    const status = element("p", { className: "search-status", role: "status" });
    const list = element("ul", { className: "search-list" });
    const more = element("button", { type: "button", className: "search-more", hidden: true });
    let query = readQuery("");
    let entries = [];
    let addressTimer = 0;

    function showMore() {
      const shown = list.children.length;
      const next = entries.slice(shown, shown + ROWS_AT_ONCE);
      list.append(
        ...next.map((entry) => element("li", {}, rowLink(resultRow(entry, root), query, {}))),
      );
      const left = entries.length - list.children.length;
      more.hidden = left === 0;
      more.textContent = `Show more (${left} left)`;
      return list.children[shown];
    }

    function update() {
      query = readQuery(input.value);
      entries = results(symbols, query);
      list.replaceChildren();
      showMore();
      status.textContent = statusText(symbols.state, query, entries.length);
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

    symbols.onChange = update;
    input.addEventListener("input", () => {
      update();
      clearTimeout(addressTimer);
      addressTimer = setTimeout(updateAddress, ADDRESS_DELAY_MS);
    });
    form.addEventListener("submit", (event) => {
      event.preventDefault();
      updateAddress();
    });
    // So that Back returns to these results.
    list.addEventListener("click", updateAddress);
    more.addEventListener("click", () => showMore()?.querySelector("a").focus());

    container.replaceChildren(form, status, list, more);
    input.value = new URL(window.location.href).searchParams.get("q") || "";
    symbols.load();
    if (!input.value) {
      input.focus();
    }
    return () => {
      input.focus();
      input.select();
    };
  }

  function start() {
    const container = document.querySelector(".search[data-root][data-page]");
    if (!container) {
      return;
    }
    const { root, page } = container.dataset;
    const symbols = symbolIndex(root);
    const resultsContainer = document.querySelector("[data-search-page]");
    const openSearch = resultsContainer
      ? fillSearchPage(resultsContainer, root, symbols)
      : createDialog(root, page, symbols);
    const button = element(
      "button",
      { type: "button", className: "search-button", "aria-keyshortcuts": "Control+K Meta+K /" },
      element("span", {}, "Search"),
      element("kbd", { "aria-hidden": "true" }, shortcutLabel(navigator.platform)),
    );
    button.addEventListener("click", openSearch);
    container.append(button);
    container.hidden = false;
    document.addEventListener("keydown", (event) => {
      if (!event.defaultPrevented && asksForSearch(event, event.target)) {
        event.preventDefault();
        openSearch();
      }
    });
  }

  if (typeof module !== "undefined" && module.exports) {
    module.exports = {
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
      statusText,
      asksForSearch,
      isTypedInto,
      shortcutLabel,
      movedTo,
    };
  } else {
    start();
  }
})();
