// Serves a built site over HTTP for the tests in a browser.
import { createReadStream } from "node:fs";
import { stat } from "node:fs/promises";
import { createServer } from "node:http";
import { extname, join } from "node:path";

// Where the site is served: below a path, as on GitHub Pages, where Pagefind
// would look for it at the root by itself.
const PREFIX = "/rinx/v1/";
const SLOW_MS = 500;
const TYPES = { ".html": "text/html", ".js": "text/javascript", ".css": "text/css" };

export class SiteServer {
  // A part of the addresses that are not found.
  missing = null;
  // A part of the addresses that are answered late.
  slow = null;

  // Serves the directory `site` at a free port of this machine.
  static async start(site) {
    const server = new SiteServer();
    server.http = createServer((request, response) => server.#answer(site, request, response));
    await new Promise((resolve) => server.http.listen(0, "127.0.0.1", resolve));
    return server;
  }

  async #answer(site, request, response) {
    const { pathname } = new URL(request.url, "http://localhost");
    const file = join(site, decodeURIComponent(pathname.slice(PREFIX.length)));
    const isFound =
      pathname.startsWith(PREFIX) &&
      !(this.missing && pathname.includes(this.missing)) &&
      (await stat(file).catch(() => null))?.isFile();
    if (!isFound) {
      response.writeHead(404).end();
      return;
    }
    if (this.slow && pathname.includes(this.slow)) {
      await new Promise((resolve) => setTimeout(resolve, SLOW_MS));
    }
    response.writeHead(200, { "content-type": TYPES[extname(file)] ?? "application/octet-stream" });
    createReadStream(file).pipe(response);
  }

  // The address of a page of the site.
  address(page) {
    return `http://127.0.0.1:${this.http.address().port}${PREFIX}${page}`;
  }

  close() {
    this.http.closeAllConnections();
    this.http.close();
  }
}
