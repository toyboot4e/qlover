// Shows the first steps for the platform of the visitor, or for the one that they chose. Loaded
// before the steps, so that those for another platform are not drawn first.
const platformKey = "platform";
const androidPattern = /Android/u;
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
    choice.setAttribute("aria-pressed", choice.dataset.platformChoice === id);
  }
}

for (const choice of platformChoices) {
  choice.addEventListener("click", () => {
    sessionStorage.setItem(platformKey, choice.dataset.platformChoice);
    showPlatform(choice.dataset.platformChoice);
    scrollTo({ top: 0, behavior: "instant" });
    document.dispatchEvent(new Event("platformchange"));
  });
}

const chosen = sessionStorage.getItem(platformKey);
if (platformChoices.some((choice) => choice.dataset.platformChoice === chosen)) {
  showPlatform(chosen);
} else {
  showPlatform(detectPlatform());
}
