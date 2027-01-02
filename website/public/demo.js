// Writes the sentence of the demo, a word or two for each chord, and rejects every other chord.
const touchScreen = matchMedia("(hover: none) and (pointer: coarse)");

class Demo {
  constructor(root) {
    this.words = [...root.querySelectorAll("[data-chord]")];
    this.list = this.words[0].parentElement;
    this.keys = [...root.querySelectorAll("[data-key]")];
    this.message = root.querySelector("[data-message]");
    this.done = root.querySelector("[data-done]");
    this.again = root.querySelector("[data-again]");
    // The steno key that each key of the keyboard presses, by its place and not by its character.
    this.keymap = new Map(this.keys.map((key) => [key.dataset.code, key.dataset.key]));
    // The one key that lights up for each steno key: the bottom one of both `S`.
    this.lights = new Map(this.keys.map((key) => [key.dataset.key, key]));
    this.down = new Set();
    this.chord = new Set();
  }

  start() {
    this.restart();
    for (const key of this.keys) {
      key.addEventListener("click", () => this.tap(key.dataset.key));
      key.addEventListener("animationend", () => key.removeAttribute("data-right"));
    }
    this.again.addEventListener("click", () => this.restart());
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

  get expected() {
    return this.words[this.written]?.dataset.chord.split(" ");
  }

  restart() {
    this.written = 0;
    this.clear();
    this.message.textContent = this.instruction();
  }

  instruction() {
    if (this.expected === undefined) {
      const text = this.words
        .map((word) => word.querySelector("[data-words]").textContent)
        .join(" ");
      return `🎉 ${text.length} characters in ${this.words.length} chords. You are ready to steno.`;
    }
    if (touchScreen.matches) {
      return "Tap the green keys.";
    }
    return "Press the green keys together, then let go.";
  }

  clear() {
    this.down.clear();
    this.chord.clear();
    this.draw();
  }

  draw() {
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
    if (this.down.delete(event.code) && this.down.size === 0) {
      this.judge();
    }
  }

  // A tap holds its key until there are as many as the word needs, as a pointer presses only one.
  tap(key) {
    if (this.expected === undefined) {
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
    this.message.textContent = this.instruction();
    this.clear();
  }
}

for (const root of document.querySelectorAll("[data-demo]")) {
  new Demo(root).start();
}
