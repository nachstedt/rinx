// Tests for site_server.mjs: `bazel test //tests/js:all`.
import assert from "node:assert/strict";
import { mkdtemp, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, before, test } from "node:test";

import { SiteServer } from "./site_server.mjs";

let directory;
let server;
before(async () => {
  directory = await mkdtemp(join(tmpdir(), "site-server-test-"));
  await writeFile(join(directory, "pears.html"), "<p>Pears</p>");
  server = await SiteServer.start(directory);
});
after(async () => {
  server.close();
  await rm(directory, { recursive: true });
});

test("a file of the site is served with its type", async () => {
  // When
  const response = await fetch(server.address("pears.html"));
  // Then
  assert.equal(response.headers.get("content-type"), "text/html");
  assert.equal(await response.text(), "<p>Pears</p>");
});

test("no other address is found", async () => {
  for (const url of [server.address("figs.html"), new URL("/pears.html", server.address("")).href]) {
    // When / Then
    assert.equal((await fetch(url)).status, 404);
  }
});

test("a file said to be missing is not found", async () => {
  // Given
  server.missing = "/pears";
  // When / Then
  assert.equal((await fetch(server.address("pears.html"))).status, 404);
  server.missing = null;
});

test("a file said to be slow comes late", async () => {
  // Given
  server.slow = "/pears";
  const start = performance.now();
  // When
  const response = await fetch(server.address("pears.html"));
  // Then
  assert.equal(await response.text(), "<p>Pears</p>");
  assert.ok(performance.now() - start > 400);
  server.slow = null;
});
