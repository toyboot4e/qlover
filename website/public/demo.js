// Writes the sentence of the demo, a word or two for each chord, and rejects every other chord.
// Also tests how many keys the keyboard reads at once.

class Demo {
  constructor(root) {
    this.words = [...root.querySelectorAll("[data-chord]")];
    this.list = this.words[0].parentElement;
    this.keys = [...root.querySelectorAll("[data-key]")];
    this.done = root.querySelector("[data-done]");
    this.again = root.querySelector("[data-again]");
    this.writing = root.querySelector("[data-writing]");
    this.test = root.querySelector("[data-test]");
    this.most = root.querySelector("[data-most]");
    this.tabs = [...root.querySelectorAll("[data-tab]")];
    this.caps = new Map(
      [...root.querySelectorAll("[data-code]")].map((cap) => [cap.dataset.code, cap]),
    );
    // The steno key that each key of the keyboard presses, by its place and not by its character.
    this.keymap = new Map(this.keys.map((key) => [key.dataset.code, key.dataset.key]));
    // The one key that lights up for each steno key: the bottom one of both `S`.
    this.lights = new Map(this.keys.map((key) => [key.dataset.key, key]));
    this.down = new Set();
    this.chord = new Set();
  }

  start() {
    this.restart();
    if (location.hash === "#rollover") {
      this.show("rollover");
    }
    for (const key of this.keys) {
      key.addEventListener("click", () => this.tap(key.dataset.key));
      key.addEventListener("animationend", () => key.removeAttribute("data-right"));
    }
    this.again.addEventListener("click", () => this.restart());
    for (const tab of this.tabs) {
      tab.addEventListener("click", () => this.show(tab.dataset.tab));
    }
    this.list.addEventListener("animationend", (event) => {
      // Those of the words get here too.
      if (event.target === this.list) {
        this.list.removeAttribute("data-rejected");
      }
    });
    document.addEventListener("keydown", (event) => this.press(event));
    document.addEventListener("keyup", (event) => this.release(event));
    window.addEventListener("blur", () => this.clear());
  }

  get testing() {
    return !this.test.hidden;
  }

  get expected() {
    return this.words[this.written]?.dataset.chord.split(" ");
  }

  restart() {
    this.written = 0;
    this.clear();
  }

  show(name) {
    for (const tab of this.tabs) {
      tab.setAttribute("aria-pressed", tab.dataset.tab === name);
    }
    this.writing.hidden = name !== "steno";
    this.test.hidden = name !== "rollover";
    this.most.textContent = "0";
    this.clear();
  }

  clear() {
    this.down.clear();
    this.chord.clear();
    this.draw();
  }

  drawTest() {
    for (const [code, cap] of this.caps) {
      cap.toggleAttribute("data-held", this.down.has(code));
      cap.removeAttribute("data-next");
    }
    this.most.textContent = String(Math.max(Number(this.most.textContent), this.down.size));
    this.done.hidden = true;
  }

  draw() {
    if (this.testing) {
      this.drawTest();
      return;
    }
    for (const cap of this.caps.values()) {
      cap.removeAttribute("data-held");
    }
    for (const [steno, key] of this.lights) {
      key.toggleAttribute("data-held", this.chord.has(steno));
      key.toggleAttribute("data-next", this.expected?.includes(steno) ?? false);
    }
    for (const [index, word] of this.words.entries()) {
      word.toggleAttribute("data-written", index < this.written);
      if (index === this.written) {
        word.setAttribute("aria-current", "step");
      } else {
        word.removeAttribute("aria-current");
      }
    }
    this.done.hidden = this.expected !== undefined;
  }

  press(event) {
    // Shortcuts are not chords, and macOS does not tell when their keys go up.
    if (event.ctrlKey || event.metaKey || event.altKey) {
      this.clear();
      return;
    }
    if (this.testing) {
      if (this.caps.has(event.code)) {
        event.preventDefault();
        this.down.add(event.code);
        this.draw();
      }
      return;
    }
    if (event.repeat || this.expected === undefined) {
      return;
    }
    const key = this.keymap.get(event.code);
    if (key === undefined) {
      return;
    }
    // Firefox searches the page by the quote.
    event.preventDefault();
    if (this.down.size === 0) {
      this.chord.clear();
    }
    this.down.add(event.code);
    this.chord.add(key);
    this.draw();
  }

  release(event) {
    if (!this.down.delete(event.code)) {
      return;
    }
    if (this.testing) {
      this.draw();
    } else if (this.down.size === 0) {
      this.judge();
    }
  }

  // A tap holds its key until there are as many as the word needs, as a pointer presses only one.
  tap(key) {
    if (this.testing || this.expected === undefined) {
      return;
    }
    if (!this.chord.delete(key)) {
      this.chord.add(key);
    }
    this.draw();
    if (this.chord.size === this.expected.length) {
      this.judge();
    }
  }

  judge() {
    if (this.chord.symmetricDifference(new Set(this.expected)).size > 0) {
      this.list.setAttribute("data-rejected", "");
      this.clear();
      return;
    }
    this.written += 1;
    for (const [steno, key] of this.lights) {
      key.toggleAttribute("data-right", this.chord.has(steno));
    }
    this.list.removeAttribute("data-rejected");
    this.clear();
    // It may be below the edge of the screen.
    this.done.scrollIntoView({ block: "nearest" });
  }
}

for (const root of document.querySelectorAll("[data-demo]")) {
  new Demo(root).start();
}
