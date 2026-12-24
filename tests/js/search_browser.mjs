// Searches the built documentation site in headless Chrome, over HTTP and from
// disk: what search.test.js cannot see, as it has no page, no Pagefind and no
// index Bazel built. tests/test_search_browser.sh runs it:
//
//   node search_browser.mjs <Chrome> <root of //docs:site>
//
// It names pages, titles and sentences of docs/features/. Where one was
// reworded, name another.
import assert from "node:assert/strict";
import { createReadStream } from "node:fs";
import { stat } from "node:fs/promises";
import { createServer } from "node:http";
import { extname, join } from "node:path";
import { after, before, describe, it } from "node:test";
import { pathToFileURL } from "node:url";
import { Browser } from "./chrome.mjs";

const [chrome, site] = process.argv.slice(2);

// Where the site is served: below a path, as on GitHub Pages, where Pagefind
// would look for it at the root by itself.
const PREFIX = "/rinx/v1/";
const TYPES = { ".html": "text/html", ".js": "text/javascript", ".css": "text/css" };

const START = "docs/features/tables/tables.html";
const IS_OPEN = `document.querySelector("dialog.search-dialog")?.open`;
const IS_DONE = `/result|matches/.test(document.querySelector(".search-status").textContent)`;
const NOTE = `document.querySelector(".search-note").textContent`;
const FIRST_ROW = `document.querySelector(".search-row")`;

let browser;
let server;
// A part of the addresses the server does not find.
let missing = null;

before(async () => {
  browser = await Browser.launch(chrome);
  server = createServer(async (request, response) => {
    const { pathname } = new URL(request.url, "http://localhost");
    const file = join(site, decodeURIComponent(pathname.slice(PREFIX.length)));
    const isFound =
      pathname.startsWith(PREFIX) &&
      !(missing && pathname.includes(missing)) &&
      (await stat(file).catch(() => null))?.isFile();
    if (!isFound) {
      response.writeHead(404).end();
      return;
    }
    response.writeHead(200, { "content-type": TYPES[extname(file)] ?? "application/octet-stream" });
    createReadStream(file).pipe(response);
  });
  await new Promise((resolve) => server.listen(0, "127.0.0.1", resolve));
});

after(async () => {
  server?.closeAllConnections();
  server?.close();
  await browser?.close();
});

const fromServer = (page) => `http://127.0.0.1:${server.address().port}${PREFIX}${page}`;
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
  before(() => (missing = "/_search/"));
  after(() => (missing = null));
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
