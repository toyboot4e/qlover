// Shows the buttons that copy the commands beside them, which do nothing without this.
const doneMs = 2000;

for (const button of document.querySelectorAll("[data-copy]")) {
  let timer;
  button.hidden = false;
  button.addEventListener("click", async () => {
    const code = button.parentElement.querySelector("code");
    try {
      await navigator.clipboard.writeText(code.textContent);
      button.textContent = "Copied";
    } catch {
      getSelection().selectAllChildren(code);
      button.textContent = "Selected";
    }
    clearTimeout(timer);
    timer = setTimeout(() => {
      button.textContent = "Copy";
    }, doneMs);
  });
}
