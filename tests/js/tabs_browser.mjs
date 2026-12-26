// Switches the tabs of a built site in headless Chrome: what tabs.test.js cannot
// see, as it has no style sheet, no layout and no real clicks.
// tests/test_tabs_browser.sh writes the site and runs it:
//
//   node tabs_browser.mjs <Chrome> <root of the site> <directory of the pages>
//
// Each page has the same three sets of tabs, of which the reStructuredText is far
// longer than the Markdown. Below them is a label, `below` on apples.html.
import assert from "node:assert/strict";
import { after, before, describe, it } from "node:test";
import { Browser } from "./chrome.mjs";
import { SiteServer } from "./site_server.mjs";

const [chrome, site, directory] = process.argv.slice(2);

const RST = ["rst", "rst", "rst"];
const MYST = ["myst", "myst", "myst"];
// The formats shown, by what the style sheet does.
const SHOWN = `[...document.querySelectorAll(".sd-tab-content")]
  .filter((content) => content.checkVisibility())
  .map((content) => content.previousElementSibling.dataset.syncId)`;
// After two frames the browser has done what it does by itself after a change.
const SETTLE = `new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done)))`;

// So that a browser that never answers fails the test.
const LIMIT = { timeout: 60_000 };

// The label of a tab in the set at `position`, counted from 0.
const label = (position, id) => `label[for="sd-tab-item-${2 * position + (id === "rst" ? 1 : 2)}"]`;
const topOf = (selector) => `document.querySelector(${JSON.stringify(selector)}).getBoundingClientRect().top`;

let browser;
let server;

before(async () => {
  browser = await Browser.launch(chrome);
  server = await SiteServer.start(site);
});

after(async () => {
  server?.close();
  await browser?.close();
});

const address = (page) => server.address(directory + page);
const settle = (tab) => tab.send("Runtime.evaluate", { expression: SETTLE, awaitPromise: true });

// Opens a page as one who has not chosen yet.
async function openFirst(page) {
  const tab = await browser.open(address(page));
  await tab.evaluate("localStorage.clear()");
  await tab.goTo(address(page));
  assert.deepEqual(await tab.evaluate(SHOWN), RST);
  return tab;
}

// Scrolls until the set at `position` is in the upper part of the window.
async function scrollTo(tab, position) {
  await tab.evaluate(`window.scrollBy({ top: ${topOf(label(position, "rst"))} - 100, behavior: "instant" })`);
  await settle(tab);
}

// Opens a page and chooses Markdown there.
async function chooseMarkdown(page) {
  const tab = await openFirst(page);
  await scrollTo(tab, 0);
  await tab.click(label(0, "myst"));
  await tab.waitFor(`${SHOWN}.join() === "${MYST}"`);
  return tab;
}

describe("a chosen tab", LIMIT, () => {
  it("is chosen in all sets by a click, and the set keeps its place", async () => {
    // Given
    const tab = await openFirst("pears.html");
    await scrollTo(tab, 2);
    const [top, height] = await tab.evaluate(`[${topOf(label(2, "rst"))}, document.body.scrollHeight]`);
    // When
    await tab.click(label(2, "myst"));
    await settle(tab);
    // Then
    assert.deepEqual(await tab.evaluate(SHOWN), MYST);
    assert.ok((await tab.evaluate("document.body.scrollHeight")) < height - 500, "the sets above became shorter");
    assert.ok(Math.abs((await tab.evaluate(topOf(label(2, "rst")))) - top) < 1.5);
    assert.deepEqual(tab.errors, []);
  });

  it("is chosen in all sets by the arrow keys, and the set keeps its place", async () => {
    // Given
    const tab = await openFirst("pears.html");
    await scrollTo(tab, 1);
    await tab.click(label(1, "rst"));
    await settle(tab);
    const top = await tab.evaluate(topOf(label(1, "rst")));
    for (const [key, formats] of [["ArrowRight", MYST], ["ArrowLeft", RST]]) {
      // When
      await tab.press(key);
      await settle(tab);
      // Then
      assert.deepEqual(await tab.evaluate(SHOWN), formats);
      assert.ok(Math.abs((await tab.evaluate(topOf(label(1, "rst")))) - top) < 1.5, key);
    }
    assert.deepEqual(tab.errors, []);
  });

  it("is chosen on the next page from the first moment", async () => {
    // Given
    const tab = await chooseMarkdown("pears.html");
    // Time enough to show the page without the script.
    await tab.send("Network.setCacheDisabled", { cacheDisabled: true });
    server.slow = "/tabs.js";
    // When
    await tab.goTo(address("apples.html"));
    server.slow = null;
    // Then
    assert.deepEqual(await tab.evaluate(SHOWN), MYST);
    const shifts = await tab.send("Runtime.evaluate", {
      expression: `new Promise((done) => {
        new PerformanceObserver((list) => done(list.getEntries().length)).observe({ type: "layout-shift", buffered: true });
        setTimeout(() => done(0), 300);
      })`,
      awaitPromise: true,
      returnByValue: true,
    });
    assert.equal(shifts.result.value, 0);
  });

  it("is chosen on the page the reader goes back to", async () => {
    // Given
    const tab = await openFirst("pears.html");
    await tab.goTo(address("apples.html"));
    await scrollTo(tab, 0);
    await tab.click(label(0, "myst"));
    await tab.waitFor(`${SHOWN}.join() === "${MYST}"`);
    // When
    await tab.evaluate("history.back()");
    // Then
    await tab.waitFor(`location.pathname.endsWith("pears.html") && ${SHOWN}.join() === "${MYST}"`);
    assert.equal(await tab.evaluate(`localStorage.getItem("rinx-tabs-markup")`), "myst");
  });

  it("does not keep a link from its target below", async () => {
    // Given
    const tab = await chooseMarkdown("pears.html");
    // When
    await tab.goTo(address("apples.html#below"));
    await settle(tab);
    // Then
    assert.deepEqual(await tab.evaluate(SHOWN), MYST);
    const top = await tab.evaluate(topOf("#below"));
    assert.ok(Math.abs(top) < 60, `the target is at ${top}`);
  });
});

it("without scripts each set switches by itself", LIMIT, async () => {
  // Given
  const tab = await browser.open(address("pears.html"), { scripts: false });
  // At once, as the first set is in view and no frame is ever announced here.
  // When
  await tab.click(label(0, "myst"));
  // Then
  await tab.waitFor(`${SHOWN}.join() === "myst,rst,rst"`);
  // When
  await tab.press("ArrowLeft");
  // Then
  await tab.waitFor(`${SHOWN}.join() === "${RST}"`);
});
