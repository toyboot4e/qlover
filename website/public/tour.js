// Plays the scene of the step in view, as far as the page is scrolled through that step.
const steps = [...document.querySelectorAll("[data-step]")];
const bars = document.querySelectorAll("[data-bar]");
const textList = document.querySelector("[data-texts]");
const texts = [...textList.querySelectorAll("[data-text]")];
const desktop = document.querySelector("[data-desktop]");
const scenes = [...desktop.querySelectorAll("[data-scene]")];
// The part of a step after which its scene rests, and its text tells of the next one.
const playedPart = 0.75;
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

function play(scene, progress) {
  for (const other of scenes) {
    other.toggleAttribute("data-active", other === scene);
  }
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
  for (const text of texts) {
    const isActive = text.dataset.text === step.dataset.step;
    text.toggleAttribute("data-active", isActive);
    text.toggleAttribute("data-played", isActive && progress === 1);
  }
  for (const bar of bars) {
    bar.toggleAttribute("data-on", bar.dataset.bar === step.dataset.step);
  }
  play(
    scenes.find((scene) => scene.dataset.scene === step.dataset.step),
    progress,
  );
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

// A link that the keyboard reaches may be in a text that does not show.
textList.addEventListener("focusin", ({ target }) => {
  const text = target.closest("[data-text]");
  if (!text.hasAttribute("data-active")) {
    steps[texts.indexOf(text)].scrollIntoView();
  }
});
addEventListener("scroll", schedule, { passive: true });
addEventListener("resize", schedule);
reducedMotion.addEventListener("change", schedule);
update();
