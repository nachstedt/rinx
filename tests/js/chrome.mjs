// Drives headless Chrome over the DevTools protocol, with Node.js alone.
import { spawn } from "node:child_process";
import { mkdtemp, readFile, rm } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";

// Long enough for a busy machine: only a failing test waits for all of it.
const TIMEOUT_MS = 10_000;
const POLL_MS = 20;

const CTRL = 2;
const KEYS = {
  Enter: { code: "Enter", windowsVirtualKeyCode: 13, text: "\r" },
  "Control+k": { key: "k", code: "KeyK", windowsVirtualKeyCode: 75, modifiers: CTRL },
};

// Runs `probe` until it returns something true, which is returned.
async function until(what, probe) {
  const end = Date.now() + TIMEOUT_MS;
  for (;;) {
    const value = await probe();
    if (value) {
      return value;
    }
    if (Date.now() > end) {
      throw new Error(`timed out waiting for ${what}`);
    }
    await new Promise((resolve) => setTimeout(resolve, POLL_MS));
  }
}

// One tab. The errors no script caught are collected in `errors`.
class Tab {
  constructor(browser, sessionId) {
    this.browser = browser;
    this.sessionId = sessionId;
    this.errors = [];
  }

  send(method, params) {
    return this.browser.send(method, params, this.sessionId);
  }

  async evaluate(expression) {
    const { result, exceptionDetails } = await this.send("Runtime.evaluate", {
      expression,
      returnByValue: true,
    });
    if (exceptionDetails) {
      throw new Error(`${expression}: ${exceptionDetails.exception?.description}`);
    }
    return result.value;
  }

  // Waits until a JavaScript expression is true in the page, which may be
  // another one by then.
  async waitFor(expression) {
    try {
      return await until(expression, () => this.evaluate(expression).catch(() => false));
    } catch (error) {
      const address = await this.evaluate("location.href").catch(() => "a page that is gone");
      throw new Error(`${error.message}, on ${address}`);
    }
  }

  // Presses one of `KEYS`.
  async press(name) {
    const event = { key: name, ...KEYS[name] };
    await this.send("Input.dispatchKeyEvent", { type: event.text ? "keyDown" : "rawKeyDown", ...event });
    await this.send("Input.dispatchKeyEvent", { ...event, type: "keyUp", text: undefined });
  }

  // Puts text where the focus is, as typing it does.
  type(text) {
    return this.send("Input.insertText", { text });
  }
}

export class Browser {
  #pending = new Map();
  #tabs = new Map();
  #lastId = 0;

  // Starts the Chrome at `executable`, with a profile of its own.
  static async launch(executable) {
    const browser = new Browser();
    browser.profile = await mkdtemp(join(tmpdir(), "rinx-search-"));
    browser.process = spawn(
      executable,
      [
        "--headless=new",
        "--remote-debugging-port=0",
        `--user-data-dir=${browser.profile}`,
        "--no-first-run",
        "--disable-gpu",
        // The theme's web fonts must not wait for the network.
        "--host-resolver-rules=MAP * ~NOTFOUND, EXCLUDE 127.0.0.1",
        "about:blank",
      ],
      { stdio: ["ignore", "ignore", "pipe"] },
    );
    // It would outlive this process, however that ends.
    process.once("exit", () => browser.process.kill());
    let said = "";
    let end = null;
    browser.process.stderr.on("data", (data) => (said += data));
    browser.process.once("error", (error) => (end = error.message));
    browser.process.once("exit", (status) => (end ??= `it ended with status ${status}`));

    // Chrome writes the port it chose, and the path to connect to.
    const [port, path] = await until("Chrome to start", async () => {
      if (end) {
        throw new Error(`Chrome (${executable}) does not start: ${end}\n${said}`);
      }
      const written = await readFile(join(browser.profile, "DevToolsActivePort"), "utf8").catch(() => "");
      const lines = written.split("\n");
      return lines.length > 1 && lines;
    });
    browser.socket = new WebSocket(`ws://127.0.0.1:${port}${path}`);
    browser.socket.onmessage = ({ data }) => browser.#receive(JSON.parse(data));
    browser.socket.onclose = () => browser.#abandon();
    await new Promise((resolve, reject) => {
      browser.socket.onopen = resolve;
      browser.socket.onerror = () => reject(new Error("cannot connect to Chrome"));
    });
    return browser;
  }

  #receive({ id, result, error, method, params, sessionId }) {
    if (method === "Runtime.exceptionThrown") {
      const { exception, text } = params.exceptionDetails;
      this.#tabs.get(sessionId)?.errors.push(exception?.description ?? text);
    }
    const waiting = this.#pending.get(id);
    this.#pending.delete(id);
    if (error) {
      waiting?.reject(new Error(error.message));
    } else {
      waiting?.resolve(result);
    }
  }

  // Lets nobody wait for a Chrome that is gone.
  #abandon() {
    for (const { reject } of this.#pending.values()) {
      reject(new Error("Chrome is gone"));
    }
    this.#pending.clear();
  }

  send(method, params = {}, sessionId = undefined) {
    const id = ++this.#lastId;
    return new Promise((resolve, reject) => {
      this.#pending.set(id, { resolve, reject });
      this.socket.send(JSON.stringify({ id, method, params, sessionId }));
    });
  }

  // Opens a page in a tab of its own and waits until it is loaded.
  async open(url) {
    const { targetId } = await this.send("Target.createTarget", { url: "about:blank" });
    const { sessionId } = await this.send("Target.attachToTarget", { targetId, flatten: true });
    const tab = new Tab(this, sessionId);
    this.#tabs.set(sessionId, tab);
    await tab.send("Runtime.enable");
    await tab.send("Page.navigate", { url });
    await tab.waitFor(`location.href !== "about:blank" && document.readyState === "complete"`);
    return tab;
  }

  async close() {
    const ended = new Promise((resolve) => this.process.once("exit", resolve));
    await this.send("Browser.close").catch(() => this.process.kill());
    await ended;
    // Its helpers may still write to it for a moment.
    await rm(this.profile, { recursive: true, force: true, maxRetries: 5, retryDelay: 100 });
  }
}
