// Loaded before the body, so that the page is not drawn in the wrong theme or without clovers first.
const root = document.documentElement;
const key = "theme";
// The color of the page before its stylesheet is there.
const scheme = document.querySelector('meta[name="color-scheme"]');

function apply(theme) {
  if (theme === "light" || theme === "dark") {
    root.dataset.theme = theme;
    scheme.content = theme;
  } else {
    delete root.dataset.theme;
    scheme.content = "light dark";
  }
}

apply(localStorage.getItem(key));

// The clovers of the page before, until `meadow.js` draws them.
const field = sessionStorage.getItem("field");
if (field !== null) {
  root.style.setProperty("--field", `url("${field}")`);
}

document.addEventListener("DOMContentLoaded", () => {
  const choices = [...document.querySelectorAll("[data-theme-choice]")];
  function mark() {
    for (const choice of choices) {
      const isChosen = choice.dataset.themeChoice === (root.dataset.theme ?? "system");
      choice.setAttribute("aria-pressed", isChosen);
    }
  }
  for (const choice of choices) {
    choice.addEventListener("click", () => {
      localStorage.setItem(key, choice.dataset.themeChoice);
      apply(choice.dataset.themeChoice);
      mark();
    });
  }
  mark();
});
