// Shows the first steps for the platform of the visitor, or for the one that they chose. Loaded
// before the steps, so that those for another platform are not drawn first.
const platformKey = "platform";
const androidPattern = /Android/u;
const platformList = document.querySelector("[data-platforms]");
const platformChoices = [...document.querySelectorAll("[data-platform-choice]")];

function detectPlatform() {
  const platform = navigator.userAgentData?.platform ?? navigator.platform;
  if (platform.startsWith("Win")) {
    return "windows";
  }
  // Browsers do not tell X11 from Wayland. Android calls itself Linux too.
  if (platform.startsWith("Linux") && !androidPattern.test(navigator.userAgent)) {
    return "linux-wayland";
  }
  return "macos";
}

function showPlatform(id) {
  document.documentElement.dataset.platform = id;
  for (const choice of platformChoices) {
    const isShown = choice.dataset.platformChoice === id;
    choice.setAttribute("aria-pressed", isShown);
    if (isShown) {
      platformList.scrollLeft =
        choice.offsetLeft - (platformList.clientWidth - choice.offsetWidth) / 2;
    }
  }
}

// Tells on which sides the list has more to scroll to, which fade out.
function showMore() {
  const { scrollLeft, clientWidth, scrollWidth } = platformList;
  platformList.toggleAttribute("data-more-before", scrollLeft > 1);
  platformList.toggleAttribute("data-more-after", scrollLeft + clientWidth < scrollWidth - 1);
}

platformList.addEventListener("scroll", showMore, { passive: true });
new ResizeObserver(showMore).observe(platformList);

for (const choice of platformChoices) {
  choice.addEventListener("click", () => {
    sessionStorage.setItem(platformKey, choice.dataset.platformChoice);
    showPlatform(choice.dataset.platformChoice);
    // Only one of them scrolls, by the kind of the pointer.
    for (const area of [document.scrollingElement, document.querySelector("[data-scroller]")]) {
      area.scrollTo({ top: 0, behavior: "instant" });
    }
    document.dispatchEvent(new Event("platformchange"));
  });
}

const chosen = sessionStorage.getItem(platformKey);
if (platformChoices.some((choice) => choice.dataset.platformChoice === chosen)) {
  showPlatform(chosen);
} else {
  showPlatform(detectPlatform());
}
