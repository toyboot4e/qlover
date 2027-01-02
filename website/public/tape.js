// Prints the strokes of the top page on its tape, and those of the visitor.
const firstMs = 250;
// 100 words a minute.
const strokeMs = 600;
const lightMs = 300;
const feedMs = 160;
// How long the tape waits for the next stroke of the visitor.
const ownMs = 6000;
const keptLines = 40;
const still = matchMedia("(prefers-reduced-motion: reduce)");
// The steno key of each column of the tape.
const columns = "# S- T- K- P- W- H- R- A- O- * -E -U -F -R -P -B -L -G -T -S -D -Z".split(" ");

function rowOf(chord) {
  const pressed = new Set([...chord].map((key) => key.dataset.steno));
  return columns
    .map((steno) => {
      if (pressed.has(steno)) {
        return steno.replace("-", "");
      }
      return " ";
    })
    .join("");
}

// The outline of a line of the tape, with a hyphen where nothing else tells the sides apart.
function outlineOf(row) {
  const middle = columns.indexOf("A-");
  const right = columns.indexOf("-F");
  const [start, vowels, end] = [
    row.slice(0, middle),
    row.slice(middle, right),
    row.slice(right),
  ].map((part) => part.replaceAll(" ", ""));
  if (vowels === "" && end !== "") {
    return `${start}-${end}`;
  }
  return start + vowels + end;
}

class Tape {
  constructor(root) {
    this.list = root.querySelector("[data-lines]");
    this.script = [...this.list.children];
    this.next = 0;
    this.outline = root.querySelector("[data-outline]");
    this.meaning = root.querySelector("[data-meaning]");
    this.keys = [...root.querySelectorAll("[data-steno]")];
    this.keymap = new Map(
      this.keys.flatMap((key) => key.dataset.codes.split(" ").map((code) => [code, key])),
    );
    const rows = this.script.map((line) => [
      line.querySelector("[data-row]").textContent,
      line.querySelector("[data-word]").textContent,
    ]);
    this.words = new Map(rows);
    this.down = new Set();
    this.chord = new Set();
    this.waitsUntil = 0;
    // Nothing prints the script then.
    if (!still.matches) {
      this.list.replaceChildren();
      this.tell("", "");
    }
    root.setAttribute("data-ready", "");
  }

  start() {
    document.addEventListener("keydown", (event) => this.press(event));
    document.addEventListener("keyup", (event) => this.release(event));
    window.addEventListener("blur", () => this.clear());
    setTimeout(() => {
      this.run();
      setInterval(() => this.run(), strokeMs);
    }, firstMs);
  }

  run() {
    if (still.matches || document.hidden || performance.now() < this.waitsUntil) {
      return;
    }
    const line = this.script[this.next].cloneNode(true);
    this.next = (this.next + 1) % this.script.length;
    const row = line.querySelector("[data-row]").textContent;
    this.light(this.keysOf(row));
    this.print(line);
    setTimeout(() => {
      if (this.chord.size === 0) {
        this.light(new Set());
      }
    }, lightMs);
  }

  // The keys that a line has letters for.
  keysOf(row) {
    return new Set(this.keys.filter((key) => row[columns.indexOf(key.dataset.steno)] !== " "));
  }

  light(lit) {
    for (const key of this.keys) {
      key.toggleAttribute("data-down", lit.has(key));
    }
  }

  tell(row, word) {
    this.outline.textContent = outlineOf(row);
    this.meaning.textContent = word;
  }

  print(line) {
    this.tell(
      line.querySelector("[data-row]").textContent,
      line.querySelector("[data-word]").textContent,
    );
    const row = line.querySelector("[data-row]").textContent;
    const keys = this.keysOf(row);
    // From the left of the tape, 0, to its right, 1.
    const places = [...keys].map(({ dataset }) => columns.indexOf(dataset.steno) / columns.length);
    const text = line.querySelector("[data-word]").textContent || outlineOf(row);
    // `ripple.js` draws it.
    document.dispatchEvent(
      new CustomEvent("stroke", {
        detail: { keys, isOwn: line.hasAttribute("data-own"), text, places },
      }),
    );
    this.list.append(line);
    while (this.list.children.length > keptLines) {
      this.list.firstElementChild.remove();
    }
    if (!still.matches) {
      this.list.animate(
        [{ transform: `translateY(${line.offsetHeight}px)` }, { transform: "none" }],
        { duration: feedMs, easing: "ease-out" },
      );
    }
  }

  clear() {
    this.down.clear();
    this.chord.clear();
    this.light(this.chord);
  }

  press(event) {
    // Shortcuts are not chords, and macOS does not tell when their keys go up.
    if (event.ctrlKey || event.metaKey || event.altKey) {
      this.clear();
      return;
    }
    const key = this.keymap.get(event.code);
    if (key === undefined) {
      return;
    }
    // Firefox searches the page by the quote.
    event.preventDefault();
    if (event.repeat) {
      return;
    }
    this.waitsUntil = performance.now() + ownMs;
    this.down.add(event.code);
    this.chord.add(key);
    this.light(this.chord);
    this.tell(rowOf(this.chord), "");
  }

  release(event) {
    if (!this.down.delete(event.code) || this.down.size > 0) {
      return;
    }
    const row = rowOf(this.chord);
    const line = this.script[0].cloneNode(true);
    line.setAttribute("data-own", "");
    line.querySelector("[data-row]").textContent = row;
    line.querySelector("[data-word]").textContent = this.words.get(row) ?? "";
    this.print(line);
    this.waitsUntil = performance.now() + ownMs;
    this.clear();
  }
}

for (const root of document.querySelectorAll("[data-tape]")) {
  new Tape(root).start();
}
