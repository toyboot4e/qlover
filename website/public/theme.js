// Loaded before the body, so that the page is not drawn in the wrong theme first.
const root = document.documentElement;
const key = "theme";

function apply(theme) {
  if (theme === "light" || theme === "dark") {
    root.dataset.theme = theme;
  } else {
    delete root.dataset.theme;
  }
}

apply(localStorage.getItem(key));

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
  document.querySelector("#theme").hidden = false;
});
