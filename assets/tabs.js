// Switches the tabs of rinx's default template together, such as the two
// formats of every `.. markup-example::`, and remembers the choice for the next
// page. The markup is that of crates/renderer/src/blocks/markup_example.rs.
//
// Each set of tabs is a group of radio buttons that the style sheet alone
// switches, so a page without this script only loses what is above. The labels
// say what belongs together: `data-sync-group` is what the reader chooses, and
// `data-sync-id` is one answer.
//
// The template lets the page wait for this script (`blocking="render"`), so that
// a reader never sees the tabs change while the page opens. A browser that does
// not know the attribute may show them for a moment.
//
// Everything is inside one function because a page's classic scripts share a
// single scope. The functions get the page and the storage they work on, for
// tabs.test.js to run them under `node --test`; what needs a browser is tested
// by tests/js/tabs_browser.mjs.
"use strict";

(function () {
  const LABELS = "label[data-sync-group][data-sync-id]";

  function storageKey(group) {
    return `rinx-tabs-${group}`;
  }

  // The id chosen in a group, or null. `getStorage` is a function since a
  // browser that forbids storage throws at the mere mention of it.
  function readChoice(getStorage, group) {
    try {
      return getStorage().getItem(storageKey(group));
    } catch {
      return null;
    }
  }

  // Remembers the id chosen in a group, if the browser lets it.
  function writeChoice(getStorage, group, id) {
    try {
      // An older choice must not come back if there is no room for this one.
      getStorage().removeItem(storageKey(group));
      getStorage().setItem(storageKey(group), id);
    } catch {
      // The choice still holds for this page.
    }
  }

  // Checks the tabs of a group that have the id, and says whether that changed
  // any. A set without such a tab stays as it is.
  function choose(labels, group, id) {
    let isChanged = false;
    for (const { control, dataset } of labels) {
      if (control && !control.checked && dataset.syncGroup === group && dataset.syncId === id) {
        control.checked = true;
        isChanged = true;
      }
    }
    return isChanged;
  }

  // Applies the remembered choice of every group, and says whether that changed
  // any tab.
  function applyChoices(labels, getStorage) {
    const groups = new Set(labels.map((label) => label.dataset.syncGroup));
    let isChanged = false;
    for (const group of groups) {
      const id = readChoice(getStorage, group);
      isChanged = (id !== null && choose(labels, group, id)) || isChanged;
    }
    return isChanged;
  }

  // Runs `change`, which may alter heights above the element, and scrolls by
  // as much as the element moved.
  function keepInPlace(element, view, change) {
    const before = element.getBoundingClientRect().top;
    change();
    const moved = element.getBoundingClientRect().top - before;
    if (moved !== 0) {
      // Not smoothly, as the style sheet asks for elsewhere.
      view.scrollBy({ top: moved, behavior: "instant" });
    }
  }

  // The id a fragment such as `#a%20b` leads to.
  function targetId(hash) {
    const id = hash.slice(1);
    try {
      return decodeURIComponent(id);
    } catch {
      return id;
    }
  }

  // Whether the browser opens the page by a link or an address, and so at its
  // fragment. On a reload and on the way back it opens it where it was left.
  function isOpenedAnew(performance) {
    return performance.getEntriesByType("navigation")[0]?.type === "navigate";
  }

  function start(page, view) {
    const labels = [...page.querySelectorAll(LABELS)];
    const getStorage = () => view.localStorage;

    if (applyChoices(labels, getStorage) && isOpenedAnew(view.performance)) {
      // The browser may have scrolled there already, before the heights changed.
      page.getElementById(targetId(view.location.hash))?.scrollIntoView({ behavior: "instant" });
    }
    // On the way back to a page the browser shows it as it was left, so with the
    // choice of that time.
    view.addEventListener("pageshow", () => applyChoices(labels, getStorage));

    page.addEventListener("change", ({ target }) => {
      const label = labels.find(({ control }) => control === target);
      if (!label) {
        return;
      }
      const { syncGroup, syncId } = label.dataset;
      keepInPlace(label, view, () => choose(labels, syncGroup, syncId));
      writeChoice(getStorage, syncGroup, syncId);
    });
  }

  if (typeof module !== "undefined" && module.exports) {
    module.exports = {
      readChoice,
      writeChoice,
      choose,
      applyChoices,
      keepInPlace,
      targetId,
      isOpenedAnew,
      start,
    };
  } else {
    start(document, window);
  }
})();
