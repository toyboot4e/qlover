// The part of a step after which its scene rests, and the next text comes.
const playedPart = 0.6;
// The parts of that rest in which the next text fades in below, and after which it takes the place.
const fadedInPart = 0.25;
const leavingPart = 0.3;
const waitingOpacity = 0.45;
const textGap = 28;
// A text that has left moves on at the same speed, and fades out over these pixels.
const leftOpacity = 0.75;
const fadeDistance = 96;
// The part of the move of the texts after which the scene changes, unless it scrolls.
const sceneFadesFrom = 0.5;
// The part of a change of scenes after which the next one covers the other.
const coveredPart = 0.6;
// How long an arrow key scrolls, in milliseconds.
const keyDuration = 1200;
const reducedMotion = matchMedia("(prefers-reduced-motion: reduce)");

// What scrolls: all below the header, or the page on touch screens.
function findScroller() {
  const area = document.querySelector("[data-scroller]");
  if (getComputedStyle(area).overflowY === "auto") {
    return { area, areaTop: area.getBoundingClientRect().top };
  }
  return { area: document.scrollingElement, areaTop: 0 };
}

function clamp(value) {
  return Math.min(Math.max(value, 0), 1);
}

// Plays the scene of the step in view, as far as the page is scrolled through that step.
class Tour {
  constructor(root) {
    this.platform = root.closest("[data-platform-steps]").dataset.platformSteps;
    this.steps = [...root.querySelectorAll("[data-step]")];
    this.bars = root.querySelectorAll("[data-bar]");
    this.textList = root.querySelector("[data-texts]");
    this.texts = [...this.textList.querySelectorAll("[data-text]")];
    const desktop = root.querySelector("[data-desktop]");
    this.scenes = [...desktop.querySelectorAll("[data-scene]")];
    this.typed = [...desktop.querySelectorAll("[data-typed]")].map((element) => {
      const text = element.textContent;
      const shown = document.createElement("span");
      const rest = document.createElement("span");
      rest.style.visibility = "hidden";
      element.replaceChildren(shown, rest);
      const scene = element.closest("[data-scene]");
      return { text, shown, rest, scene, end: Number(element.dataset.typed) };
    });
    // Every scene starts from its beginning, without playing back to it in view.
    for (const scene of this.scenes.slice(1)) {
      this.play(scene, 0);
    }
  }

  // Starts over at once, as what is still on would play back in view.
  restart() {
    for (const scene of this.scenes) {
      for (const part of scene.querySelectorAll("[data-from]")) {
        part.removeAttribute("data-on");
        part.removeAttribute("data-undone");
      }
    }
    this.update();
  }

  // Shows a scene and, as far as it has moved on to the next one, that one above it.
  showScenes(current, moved) {
    const scene = this.scenes[current];
    // A scene that scrolls to what the next one shows is only then replaced.
    const fadesFrom = Number(scene.dataset.scrolls ?? sceneFadesFrom);
    const fade = clamp((moved - fadesFrom) / (1 - fadesFrom));
    for (const [index, other] of this.scenes.entries()) {
      const isNext = index === current + 1 && fade > 0;
      other.toggleAttribute("data-active", index === current || isNext);
      other.style.opacity = "";
      if (isNext) {
        other.style.opacity = clamp(fade / coveredPart);
        this.play(other, 0);
      }
    }
    // It leaves once it is covered, as both would let the desktop through.
    if (fade > coveredPart) {
      scene.style.opacity = (1 - fade) / (1 - coveredPart);
    }
    scene.style.setProperty("--scrolled", clamp(moved / fadesFrom));
  }

  play(scene, progress) {
    scene.style.setProperty("--progress", progress);
    for (const part of scene.querySelectorAll("[data-from]")) {
      const { from, until = Number.POSITIVE_INFINITY } = part.dataset;
      const isOn = progress >= Number(from) && progress < Number(until);
      if (isOn) {
        part.removeAttribute("data-undone");
      } else if (part.hasAttribute("data-on") && scene.hasAttribute("data-active")) {
        // Scrolling back plays the reverse of what turned it on.
        part.toggleAttribute("data-undone", progress < Number(from));
      }
      part.toggleAttribute("data-on", isOn);
    }
    for (const { text, shown, rest, end } of this.typed.filter((item) => item.scene === scene)) {
      const length = Math.round(clamp(progress / end) * text.length);
      shown.textContent = text.slice(0, length);
      rest.textContent = text.slice(length);
    }
  }

  // Returns how far a text has moved on, `scrolled` pixels after the next one took its place.
  driftOf(index, scrolled) {
    const distance = this.texts[index].offsetHeight + textGap;
    const length = this.steps[index].offsetHeight * (1 - playedPart) * (1 - leavingPart);
    return (scrolled * distance) / length;
  }

  // Scrolls from a text to the next one in the rest of a step, which goes from 0 to 1.
  showTexts(current, scrolled, rest, moved) {
    const distance = this.texts[current].offsetHeight + textGap;
    for (const [index, text] of this.texts.entries()) {
      let opacity = 0;
      let offset = 0;
      if (index === current) {
        offset = -moved * distance;
        opacity = 1 - moved * (1 - leftOpacity);
      } else if (index === current - 1) {
        const drift = this.driftOf(index, scrolled);
        offset = -(text.offsetHeight + textGap) - drift;
        opacity = leftOpacity * clamp(1 - drift / fadeDistance);
      } else if (index === current + 1) {
        offset = (1 - moved) * distance;
        opacity = clamp(rest / fadedInPart) * waitingOpacity + moved * (1 - waitingOpacity);
      }
      text.toggleAttribute("data-active", index === current);
      text.style.opacity = opacity;
      text.style.transform = `translateY(${offset}px)`;
    }
  }

  update() {
    const { area, areaTop } = findScroller();
    const line = areaTop + Number.parseFloat(getComputedStyle(this.textList).top);
    const step =
      this.steps.findLast((other) => other.getBoundingClientRect().top <= line) ?? this.steps[0];
    const { top, height } = step.getBoundingClientRect();
    // The first step starts where the page does, which is above the line.
    const start = Math.min(line, top + area.scrollTop);
    let progress = 1;
    if (!reducedMotion.matches) {
      progress = clamp((start - top) / (height * playedPart - (line - start)));
    }
    const playedLength = height * playedPart - (line - start);
    const rest = clamp((start - top - playedLength) / (height * (1 - playedPart)));
    const current = this.steps.indexOf(step);
    let moved = clamp((rest - leavingPart) / (1 - leavingPart));
    if (reducedMotion.matches || current === this.steps.length - 1) {
      moved = 0;
    }
    let scrolled = line - top;
    if (reducedMotion.matches) {
      scrolled = Number.POSITIVE_INFINITY;
    }
    this.showTexts(current, scrolled, rest, moved);
    this.showScenes(current, moved);
    for (const bar of this.bars) {
      bar.toggleAttribute("data-on", bar.dataset.bar === step.dataset.step);
    }
    this.play(this.scenes[current], progress);
  }

  // Where the page starts, and where each step has played.
  stops() {
    const { area, areaTop } = findScroller();
    const line = areaTop + Number.parseFloat(getComputedStyle(this.textList).top);
    const played = this.steps.map((step) => {
      const { top, height } = step.getBoundingClientRect();
      return Math.ceil(area.scrollTop + top - line + height * playedPart);
    });
    const end = area.scrollHeight - area.clientHeight;
    return [0, ...played.map((stop) => Math.min(stop, end))];
  }
}

const tours = [...document.querySelectorAll("[data-tour]")].map((root) => new Tour(root));

// The tour of the platform that shows, or nothing if that has only text.
function shownTour() {
  return tours.find((tour) => tour.platform === document.documentElement.dataset.platform);
}

let isWaiting = false;

function schedule() {
  if (!isWaiting) {
    isWaiting = true;
    requestAnimationFrame(() => {
      isWaiting = false;
      shownTour()?.update();
    });
  }
}

// The way that an arrow key scrolls, or nothing.
let way;
// The arrow key that is down, or nothing.
let heldKey;

function follow(time) {
  if (way === undefined) {
    return;
  }
  way.since ??= time;
  const part = clamp((time - way.since) / keyDuration);
  const top = way.from + (way.to - way.from) * part;
  findScroller().area.scrollTo({ top, behavior: "instant" });
  if (part < 1) {
    requestAnimationFrame(follow);
    return;
  }
  way = undefined;
  if (heldKey !== undefined) {
    go(heldKey === "ArrowRight");
  }
}

// Goes to the next stop, or to the one before, and plays what is between.
function go(isForward) {
  const stops = shownTour().stops();
  const { area } = findScroller();
  const from = way?.to ?? area.scrollTop;
  let to = stops.findLast((stop) => stop < from - 1);
  if (isForward) {
    to = stops.find((stop) => stop > from + 1);
  }
  if (to === undefined) {
    return;
  }
  if (reducedMotion.matches) {
    area.scrollTo({ top: to, behavior: "instant" });
    return;
  }
  const isMoving = way !== undefined;
  way = { from: area.scrollTop, to };
  if (!isMoving) {
    requestAnimationFrame(follow);
  }
}

addEventListener("keydown", (event) => {
  const isArrow = event.key === "ArrowRight" || event.key === "ArrowLeft";
  const hasModifier = event.altKey || event.ctrlKey || event.metaKey || event.shiftKey;
  // Long commands scroll sideways themselves.
  if (shownTour() !== undefined && isArrow && !hasModifier && !event.target.closest("pre, nav")) {
    event.preventDefault();
    if (!event.repeat) {
      heldKey = event.key;
      go(event.key === "ArrowRight");
    }
  } else {
    leave();
  }
});

addEventListener("keyup", (event) => {
  if (event.key === heldKey) {
    heldKey = undefined;
  }
});
// The page is not told of a key that goes up elsewhere.
addEventListener("blur", () => {
  heldKey = undefined;
});

function leave() {
  way = undefined;
  heldKey = undefined;
}

for (const type of ["wheel", "touchstart", "pointerdown"]) {
  addEventListener(type, leave, { passive: true });
}
// Captures, as only the page lets its own scrolling bubble.
addEventListener("scroll", schedule, { capture: true, passive: true });
addEventListener("resize", schedule);
reducedMotion.addEventListener("change", schedule);
document.addEventListener("platformchange", () => {
  leave();
  shownTour()?.restart();
});
shownTour()?.restart();
