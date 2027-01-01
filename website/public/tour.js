// Plays the scene of the step in view, as far as the page is scrolled through that step.
const steps = [...document.querySelectorAll("[data-step]")];
const bars = document.querySelectorAll("[data-bar]");
const textList = document.querySelector("[data-texts]");
const texts = [...textList.querySelectorAll("[data-text]")];
const desktop = document.querySelector("[data-desktop]");
const scenes = [...desktop.querySelectorAll("[data-scene]")];
// The part of a step after which its scene rests, and the next text comes.
const playedPart = 0.7;
// The parts of that rest in which the next text fades in below, and after which it takes the place.
const fadedInPart = 0.25;
const leavingPart = 0.55;
const waitingOpacity = 0.45;
const textGap = 28;
// A text that has left stays readable above the current one, until these parts of the next scene.
const leftOpacity = 0.65;
const fadesFromPart = 0.45;
const fadedOutPart = 0.65;
// The part of a change of scenes after which the next one covers the other.
const coveredPart = 0.6;
const reducedMotion = matchMedia("(prefers-reduced-motion: reduce)");

const typed = [...desktop.querySelectorAll("[data-typed]")].map((element) => {
  const text = element.textContent;
  const shown = document.createElement("span");
  const rest = document.createElement("span");
  rest.style.visibility = "hidden";
  element.replaceChildren(shown, rest);
  const { typed: end, entered } = element.dataset;
  const scene = element.closest("[data-scene]");
  return { text, shown, rest, scene, end: Number(end), entered: Number(entered) };
});

function clamp(value) {
  return Math.min(Math.max(value, 0), 1);
}

// Shows a scene and, as far as it has moved on to the next one, that one above it.
function showScenes(current, moved) {
  const scene = scenes[current];
  // A scene that scrolls to what the next one shows is only then replaced.
  const fadesFrom = Number(scene.dataset.scrolls ?? 0);
  const fade = clamp((moved - fadesFrom) / (1 - fadesFrom));
  for (const [index, other] of scenes.entries()) {
    const isNext = index === current + 1 && fade > 0;
    other.toggleAttribute("data-active", index === current || isNext);
    other.style.opacity = "";
    if (isNext) {
      other.style.opacity = clamp(fade / coveredPart);
      play(other, 0);
    }
  }
  // It leaves once it is covered, as both would let the desktop through.
  if (fade > coveredPart) {
    scene.style.opacity = (1 - fade) / (1 - coveredPart);
  }
  scene.style.setProperty("--scrolled", clamp(moved / (fadesFrom || 1)));
}

function play(scene, progress) {
  scene.style.setProperty("--progress", progress);
  for (const part of scene.querySelectorAll("[data-from]")) {
    const { from, until = Number.POSITIVE_INFINITY } = part.dataset;
    part.toggleAttribute("data-on", progress >= Number(from) && progress < Number(until));
  }
  for (const { text, shown, rest, end, entered } of typed.filter((item) => item.scene === scene)) {
    const length = entered + Math.round(clamp(progress / end) * (text.length - entered));
    shown.textContent = text.slice(0, length);
    rest.textContent = text.slice(length);
  }
}

// Scrolls from a text to the next one in the rest of a step, which goes from 0 to 1.
function showTexts(current, progress, rest, moved) {
  const distance = texts[current].offsetHeight + textGap;
  for (const [index, text] of texts.entries()) {
    let opacity = 0;
    let offset = 0;
    if (index === current) {
      offset = -moved * distance;
      opacity = 1 - moved * (1 - leftOpacity);
    } else if (index === current - 1) {
      offset = -(text.offsetHeight + textGap) - moved * distance;
      opacity = leftOpacity * clamp((fadedOutPart - progress) / (fadedOutPart - fadesFromPart));
    } else if (index === current + 1) {
      offset = (1 - moved) * distance;
      opacity = clamp(rest / fadedInPart) * waitingOpacity + moved * (1 - waitingOpacity);
    }
    text.toggleAttribute("data-active", index === current);
    text.style.opacity = opacity;
    text.style.transform = `translateY(${offset}px)`;
  }
}

function update() {
  const line = Number.parseFloat(getComputedStyle(textList).top);
  const step = steps.findLast((other) => other.getBoundingClientRect().top <= line) ?? steps[0];
  const { top, height } = step.getBoundingClientRect();
  // The first step starts where the page does, which is above the line.
  const start = Math.min(line, top + scrollY);
  let progress = 1;
  if (!reducedMotion.matches) {
    progress = clamp((start - top) / (height * playedPart - (line - start)));
  }
  const playedLength = height * playedPart - (line - start);
  const rest = clamp((start - top - playedLength) / (height * (1 - playedPart)));
  const current = steps.indexOf(step);
  let moved = clamp((rest - leavingPart) / (1 - leavingPart));
  if (reducedMotion.matches || current === steps.length - 1) {
    moved = 0;
  }
  showTexts(current, progress, rest, moved);
  showScenes(current, moved);
  for (const bar of bars) {
    bar.toggleAttribute("data-on", bar.dataset.bar === step.dataset.step);
  }
  play(scenes[current], progress);
}

let isWaiting = false;

function schedule() {
  if (!isWaiting) {
    isWaiting = true;
    requestAnimationFrame(() => {
      isWaiting = false;
      update();
    });
  }
}

addEventListener("scroll", schedule, { passive: true });
addEventListener("resize", schedule);
reducedMotion.addEventListener("change", schedule);
update();
