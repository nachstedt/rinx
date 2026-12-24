// Tests for chrome.mjs with programs standing in for a Chrome that misbehaves:
// a test must then fail rather than wait for ever.
import assert from "node:assert/strict";
import { existsSync } from "node:fs";
import { chmod, mkdtemp, readFile, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, before, test } from "node:test";

import { Browser } from "./chrome.mjs";

let directory;
before(async () => (directory = await mkdtemp(join(tmpdir(), "chrome-test-"))));
after(() => rm(directory, { recursive: true }));

// Writes a shell script that notes its process id and its profile.
async function standIn(name, body) {
  const path = join(directory, name);
  const notes = 'echo $$ > "$0.pid"; for a; do case $a in --user-data-dir=*) echo "${a#*=}" > "$0.profile";; esac; done';
  await writeFile(path, `#!/bin/sh\n${notes}\n${body}\n`);
  await chmod(path, 0o755);
  return path;
}

async function assertNothingIsLeft(path) {
  const pid = Number(await readFile(`${path}.pid`, "utf8"));
  assert.throws(() => process.kill(pid, 0), { code: "ESRCH" });
  assert.equal(existsSync((await readFile(`${path}.profile`, "utf8")).trim()), false);
}

test("launch gives up on a Chrome that never listens", { timeout: 20_000 }, async () => {
  // Given
  const path = await standIn("stalled", "exec sleep 60");

  // When / Then
  await assert.rejects(Browser.launch(path, 500), /timed out waiting for Chrome to start/);
  await assertNothingIsLeft(path);
});

test("launch reports what a Chrome that ends has said", { timeout: 20_000 }, async () => {
  // Given
  const path = await standIn("ending", "echo no display >&2; exit 3");

  // When / Then
  await assert.rejects(Browser.launch(path), /status 3\nno display/);
  await assertNothingIsLeft(path);
});

test("launch reports a program that is missing", { timeout: 20_000 }, async () => {
  // Given / When / Then
  await assert.rejects(Browser.launch(join(directory, "none")), /does not start: .*ENOENT/);
});

test("launch gives up on a Chrome that cannot be connected to", { timeout: 20_000 }, async () => {
  // Given an address where nobody listens
  const path = await standIn("deaf", "echo 'DevTools listening on ws://127.0.0.1:1/x' >&2; exec sleep 60");

  // When / Then
  await assert.rejects(Browser.launch(path), /cannot connect to Chrome/);
  await assertNothingIsLeft(path);
});
