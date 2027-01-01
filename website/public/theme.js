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
  const select = document.querySelector("#theme");
  select.value = root.dataset.theme ?? "system";
  select.hidden = false;
  select.addEventListener("change", () => {
    localStorage.setItem(key, select.value);
    apply(select.value);
  });
});
