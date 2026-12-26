// Drives headless Chrome over the DevTools protocol, with Node.js alone.
import { spawn } from "node:child_process";
import { mkdtemp, rm } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";

// Long enough for a busy machine: only a failing test waits for all of it.
const TIMEOUT_MS = 10_000;
const START_TIMEOUT_MS = 60_000;
const POLL_MS = 20;

const CTRL = 2;
const KEYS = {
  ArrowLeft: { code: "ArrowLeft", windowsVirtualKeyCode: 37 },
  ArrowRight: { code: "ArrowRight", windowsVirtualKeyCode: 39 },
  Enter: { code: "Enter", windowsVirtualKeyCode: 13, text: "\r" },
  "Control+k": { key: "k", code: "KeyK", windowsVirtualKeyCode: 75, modifiers: CTRL },
};

// Runs `probe` until it returns something true, which is returned.
async function until(what, probe, timeout = TIMEOUT_MS) {
  const end = Date.now() + timeout;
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

  // Clicks the middle of the element a selector finds, which must be in view.
  async click(selector) {
    const { x, y } = await this.evaluate(`(() => {
      const { x, y, width, height } = document.querySelector(${JSON.stringify(selector)}).getBoundingClientRect();
      return { x: x + width / 2, y: y + height / 2 };
    })()`);
    const event = { x, y, button: "left", clickCount: 1 };
    await this.send("Input.dispatchMouseEvent", { ...event, type: "mousePressed" });
    await this.send("Input.dispatchMouseEvent", { ...event, type: "mouseReleased" });
  }

  // Goes to a page and waits until it is loaded.
  async goTo(url) {
    await this.evaluate("window.isLeft = true");
    await this.send("Page.navigate", { url });
    await this.waitFor(`!window.isLeft && document.readyState === "complete"`);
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
  static async launch(executable, timeout = START_TIMEOUT_MS) {
    const browser = new Browser();
    browser.profile = await mkdtemp(join(tmpdir(), "rinx-browser-"));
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
    // It would outlive this process otherwise, but for a signal ending both.
    process.once("exit", () => browser.process.kill());
    browser.ended = new Promise((resolve) => {
      browser.process.once("error", (error) => resolve(error.message));
      // Not "exit", after which there may be more to read.
      browser.process.once("close", (status) => resolve(`it ended with status ${status}`));
    });
    try {
      await browser.#connect(await browser.#address(executable, timeout));
    } catch (error) {
      // A Chrome left running would keep this process from ending.
      await browser.close();
      throw error;
    }
    return browser;
  }

  // The address to connect to, which Chrome prints. It is also in a file of the
  // profile, but Ubuntu's Chromium has a `/tmp` of its own.
  async #address(executable, timeout) {
    let said = "";
    let end = null;
    this.process.stderr.on("data", (data) => (said += data));
    this.ended.then((reason) => (end = reason));
    return until("Chrome to start", () => {
      if (end) {
        throw new Error(`Chrome (${executable}) does not start: ${end}\n${said}`);
      }
      return /^DevTools listening on (ws:\S+)\s/m.exec(said)?.[1];
    }, timeout);
  }

  async #connect(address) {
    this.socket = new WebSocket(address);
    this.socket.onmessage = ({ data }) => this.#receive(JSON.parse(data));
    this.socket.onclose = () => this.#abandon();
    await new Promise((resolve, reject) => {
      this.socket.onopen = resolve;
      this.socket.onerror = () => reject(new Error("cannot connect to Chrome"));
    });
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
    // Sending to a closed socket is no error, and has no answer.
    if (this.socket?.readyState !== WebSocket.OPEN) {
      return Promise.reject(new Error("Chrome is gone"));
    }
    const id = ++this.#lastId;
    return new Promise((resolve, reject) => {
      this.#pending.set(id, { resolve, reject });
      this.socket.send(JSON.stringify({ id, method, params, sessionId }));
    });
  }

  // Opens a page in a tab of its own and waits until it is loaded. With
  // `scripts: false` it is a browser with scripts turned off.
  async open(url, { scripts = true } = {}) {
    const { targetId } = await this.send("Target.createTarget", { url: "about:blank" });
    const { sessionId } = await this.send("Target.attachToTarget", { targetId, flatten: true });
    const tab = new Tab(this, sessionId);
    this.#tabs.set(sessionId, tab);
    await tab.send("Runtime.enable");
    await tab.send("Emulation.setScriptExecutionDisabled", { value: !scripts });
    await tab.goTo(url);
    return tab;
  }

  async close() {
    await this.send("Browser.close").catch(() => this.process.kill("SIGKILL"));
    await this.ended;
    // Its helpers may still write to it for a moment.
    await rm(this.profile, { recursive: true, force: true, maxRetries: 5, retryDelay: 100 });
  }
}
