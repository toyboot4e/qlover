// Does for the area below the header what browsers do for a page that scrolls itself.
const scrollArea = document.querySelector("[data-scroller]");
const scrollKey = `scroll:${location.pathname}`;

if (getComputedStyle(scrollArea).overflowY === "auto") {
  // The keys that scroll need it in focus.
  if (document.activeElement === document.body) {
    scrollArea.focus({ preventScroll: true });
  }
  const [visit] = performance.getEntriesByType("navigation");
  if (visit?.type === "reload" || visit?.type === "back_forward") {
    scrollArea.scrollTo({
      top: Number(sessionStorage.getItem(scrollKey) ?? scrollArea.scrollTop),
      behavior: "instant",
    });
  }
}

addEventListener("pagehide", () => {
  sessionStorage.setItem(scrollKey, scrollArea.scrollTop);
});
