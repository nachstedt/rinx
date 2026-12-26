// Tests for assets/tabs.js with stand-ins for the page: `bazel test //tests/js:all`.
"use strict";

const assert = require("node:assert/strict");
const { test } = require("node:test");
const {
  readChoice,
  writeChoice,
  choose,
  applyChoices,
  keepInPlace,
  targetId,
  isOpenedAnew,
  start,
} = require("./tabs.js");

const forbidden = () => {
  throw new Error("SecurityError");
};

function storageOf(entries = {}) {
  const items = new Map(Object.entries(entries));
  return {
    getItem: (key) => items.get(key) ?? null,
    setItem: (key, value) => items.set(key, value),
    removeItem: (key) => items.delete(key),
  };
}

// The labels of a set of tabs, the first one chosen.
function setOf(group, ...ids) {
  const controls = [];
  return ids.map((id, position) => {
    let isChecked = position === 0;
    const control = {
      get checked() {
        return isChecked;
      },
      // As radio buttons of one name do.
      set checked(value) {
        controls.forEach((other) => other.uncheck());
        isChecked = value;
      },
      uncheck: () => (isChecked = false),
    };
    controls.push(control);
    return { control, dataset: { syncGroup: group, syncId: id }, getBoundingClientRect: () => ({ top: 0 }) };
  });
}

const chosen = (labels) => labels.filter(({ control }) => control.checked).map(({ dataset }) => dataset.syncId);

// A page with the labels, and what happened to it.
function pageOf(labels, { storage = storageOf(), type = "navigate", hash = "" } = {}) {
  const listeners = {};
  const listen = (name, listener) => (listeners[name] = listener);
  const scrolledTo = [];
  return {
    listeners,
    scrolledTo,
    page: {
      querySelectorAll: () => labels,
      getElementById: (id) => (id === "pears" ? { scrollIntoView: () => scrolledTo.push(id) } : null),
      addEventListener: listen,
    },
    view: {
      get localStorage() {
        return typeof storage === "function" ? storage() : storage;
      },
      performance: { getEntriesByType: () => [{ type }] },
      location: { hash },
      addEventListener: listen,
    },
  };
}

test("a choice is read as it was written, for its group alone", () => {
  // Given
  const storage = storageOf();
  // When
  writeChoice(() => storage, "markup", "myst");
  // Then
  assert.equal(readChoice(() => storage, "markup"), "myst");
  assert.equal(readChoice(() => storage, "system"), null);
});

test("storage that is missing or forbidden is no error", () => {
  for (const getStorage of [forbidden, () => null, () => undefined]) {
    // When / Then
    writeChoice(getStorage, "markup", "myst");
    assert.equal(readChoice(getStorage, "markup"), null);
  }
});

test("a choice that cannot be written does not leave an older one behind", () => {
  // Given
  const storage = storageOf();
  writeChoice(() => storage, "markup", "myst");
  storage.setItem = forbidden;
  // When
  writeChoice(() => storage, "markup", "rst");
  // Then
  assert.equal(readChoice(() => storage, "markup"), null);
});

test("choose checks the id in every set of the group", () => {
  // Given
  const labels = [...setOf("markup", "rst", "myst"), ...setOf("system", "rst", "myst"), ...setOf("markup", "rst", "myst")];
  // When / Then
  assert.equal(choose(labels, "markup", "myst"), true);
  assert.deepEqual(chosen(labels), ["myst", "rst", "myst"]);
  assert.equal(choose(labels, "markup", "myst"), false);
});

test("choose leaves a set without the id, and a label without a button", () => {
  // Given
  const labels = [...setOf("markup", "rst", "html"), { control: null, dataset: { syncGroup: "markup", syncId: "myst" } }];
  // When / Then
  assert.equal(choose(labels, "markup", "myst"), false);
  assert.equal(labels[0].control.checked, true);
});

test("applyChoices applies the choice of each group", () => {
  // Given
  const labels = [...setOf("markup", "rst", "myst"), ...setOf("system", "linux", "mac")];
  const storage = storageOf({ "rinx-tabs-markup": "myst", "rinx-tabs-system": "mac" });
  // When / Then
  assert.equal(applyChoices(labels, () => storage), true);
  assert.deepEqual(chosen(labels), ["myst", "mac"]);
});

test("applyChoices ignores an id no tab has", () => {
  // Given
  const labels = setOf("markup", "rst", "myst");
  const storage = storageOf({ "rinx-tabs-markup": '"]{}' });
  // When / Then
  assert.equal(applyChoices(labels, () => storage), false);
  assert.deepEqual(chosen(labels), ["rst"]);
});

test("keepInPlace scrolls by as much as the element moved", () => {
  // Given
  const scrolls = [];
  const view = { scrollBy: (options) => scrolls.push(options) };
  let top = 100;
  const element = { getBoundingClientRect: () => ({ top }) };
  // When
  keepInPlace(element, view, () => (top = 60));
  keepInPlace(element, view, () => {});
  // Then
  assert.deepEqual(scrolls, [{ top: -40, behavior: "instant" }]);
});

test("targetId decodes a fragment, and takes a broken one as it is", () => {
  // Given / When / Then
  assert.equal(targetId("#%C3%84pfel"), "Äpfel");
  assert.equal(targetId("#100%"), "100%");
  assert.equal(targetId(""), "");
});

test("isOpenedAnew tells a link from a reload", () => {
  // Given
  const performance = (...entries) => ({ getEntriesByType: () => entries });
  // When / Then
  assert.equal(isOpenedAnew(performance({ type: "navigate" })), true);
  assert.equal(isOpenedAnew(performance({ type: "reload" })), false);
  assert.equal(isOpenedAnew(performance()), false);
});

test("start applies the choice and then goes to the fragment", () => {
  // Given
  const storage = storageOf({ "rinx-tabs-markup": "myst" });
  const labels = setOf("markup", "rst", "myst");
  const { page, view, scrolledTo } = pageOf(labels, { storage, hash: "#pears" });
  // When
  start(page, view);
  // Then
  assert.deepEqual(chosen(labels), ["myst"]);
  assert.deepEqual(scrolledTo, ["pears"]);
});

test("start scrolls nowhere on a reload, without a choice or without the target", () => {
  const storage = storageOf({ "rinx-tabs-markup": "myst" });
  for (const options of [{ storage, type: "reload", hash: "#pears" }, { hash: "#pears" }, { storage, hash: "#figs" }]) {
    // Given
    const { page, view, scrolledTo } = pageOf(setOf("markup", "rst", "myst"), options);
    // When
    start(page, view);
    // Then
    assert.deepEqual(scrolledTo, []);
  }
});

test("a tab the reader chooses is chosen in all sets and remembered", () => {
  // Given
  const storage = storageOf();
  const labels = [...setOf("markup", "rst", "myst"), ...setOf("markup", "rst", "myst")];
  const { page, view, listeners } = pageOf(labels, { storage });
  start(page, view);
  // When
  labels[3].control.checked = true;
  listeners.change({ target: labels[3].control });
  // Then
  assert.deepEqual(chosen(labels), ["myst", "myst"]);
  assert.equal(readChoice(() => storage, "markup"), "myst");
});

test("sets switch together with storage forbidden", () => {
  // Given
  const labels = [...setOf("markup", "rst", "myst"), ...setOf("markup", "rst", "myst")];
  const { page, view, listeners } = pageOf(labels, { storage: forbidden });
  start(page, view);
  // When
  labels[1].control.checked = true;
  listeners.change({ target: labels[1].control });
  // Then
  assert.deepEqual(chosen(labels), ["myst", "myst"]);
});

test("a change of another field is none of a tab", () => {
  // Given
  const storage = storageOf();
  const labels = setOf("markup", "rst", "myst");
  const { page, view, listeners } = pageOf(labels, { storage });
  start(page, view);
  // When
  listeners.change({ target: {} });
  // Then
  assert.deepEqual(chosen(labels), ["rst"]);
  assert.equal(readChoice(() => storage, "markup"), null);
});

test("a page shown again takes the choice made meanwhile", () => {
  // Given
  const storage = storageOf();
  const labels = setOf("markup", "rst", "myst");
  const { page, view, listeners } = pageOf(labels, { storage });
  start(page, view);
  // When
  writeChoice(() => storage, "markup", "myst");
  listeners.pageshow();
  // Then
  assert.deepEqual(chosen(labels), ["myst"]);
});
