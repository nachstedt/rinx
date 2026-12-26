// Searches the built documentation site in headless Chrome, over HTTP and from
// disk: what search.test.js cannot see, as it has no page, no Pagefind and no
// index Bazel built. tests/test_search_browser.sh runs it:
//
//   node search_browser.mjs <Chrome> <root of //docs:site>
//
// It names pages, titles and sentences of docs/features/. Where one was
// reworded, name another.
import assert from "node:assert/strict";
import { join } from "node:path";
import { after, before, describe, it } from "node:test";
import { pathToFileURL } from "node:url";
import { Browser } from "./chrome.mjs";
import { SiteServer } from "./site_server.mjs";

const [chrome, site] = process.argv.slice(2);

const START = "docs/features/tables/tables.html";
const IS_OPEN = `document.querySelector("dialog.search-dialog")?.open`;
const IS_DONE = `/result|matches/.test(document.querySelector(".search-status").textContent)`;
const NOTE = `document.querySelector(".search-note").textContent`;
const FIRST_ROW = `document.querySelector(".search-row")`;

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

const fromServer = (page) => server.address(page);
const fromDisk = (page) => pathToFileURL(join(site, page)).href;

// Opens a page and types a query into the dialog Ctrl+K opens there.
async function search(url, query) {
  const tab = await browser.open(url);
  await tab.press("Control+k");
  await tab.waitFor(IS_OPEN);
  await tab.type(query);
  await tab.waitFor(IS_DONE);
  return tab;
}

// Follows the first result with Enter, to the element `id` on `page`.
async function assertLeadsTo(tab, page, id) {
  await tab.press("Enter");
  const target = `document.querySelector(":target")?.id`;
  await tab.waitFor(`location.pathname.endsWith(${JSON.stringify(page)}) && ${target}`);
  assert.equal(await tab.evaluate(target), id);
  assert.deepEqual(tab.errors, []);
}

function findsNames(address) {
  it("finds an object by its name", async () => {
    // When
    const tab = await search(address(START), "orchard.press");
    // Then
    await assertLeadsTo(tab, "/docs/features/domains/python_modules.html", "py:function:orchard.press");
  });

  it("finds a section by its title", async () => {
    // When
    const tab = await search(address(START), "several terms, one explanation");
    // Then
    await assertLeadsTo(tab, "/docs/features/links/glossary.html", "several-terms-one-explanation");
  });
}

describe("on a web server", () => {
  findsNames(fromServer);

  it("finds a sentence, and shows it", async () => {
    // When
    const tab = await search(fromServer(START), "wonderful once cooked");
    // Then
    assert.match(await tab.evaluate(`${FIRST_ROW}.textContent`), /wonderful once cooked/);
    assert.equal(await tab.evaluate(NOTE), "");
    await assertLeadsTo(tab, "/docs/features/links/glossary.html", "alphabetical-order");
  });

  it("lists the results for the query in the search page's address", async () => {
    // When
    const tab = await browser.open(fromServer("search.html?q=wonderful+once+cooked"));
    await tab.waitFor(IS_DONE);
    // Then
    assert.equal(await tab.evaluate(`document.querySelector(".search-input").value`), "wonderful once cooked");
    await tab.evaluate(`${FIRST_ROW}.focus()`);
    await assertLeadsTo(tab, "/docs/features/links/glossary.html", "alphabetical-order");
  });
});

describe("on a web server without _search/", () => {
  before(() => (server.missing = "/_search/"));
  after(() => (server.missing = null));
  findsNames(fromServer);

  it("says that the full text is missing", async () => {
    // When
    const tab = await search(fromServer(START), "wonderful once cooked");
    // Then
    await tab.waitFor(`/full text could not be loaded/.test(${NOTE})`);
    assert.equal(await tab.evaluate(FIRST_ROW), null);
  });
});

describe("opened from disk", () => {
  findsNames(fromDisk);

  it("says that the full text needs a web server", async () => {
    // When
    const tab = await search(fromDisk(START), "wonderful once cooked");
    // Then
    assert.match(await tab.evaluate(NOTE), /full text needs a web server/);
    assert.equal(await tab.evaluate(FIRST_ROW), null);
  });
});
