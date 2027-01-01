// Opens the instructions for the platform of the visitor, unless they chose those of macOS, which
// links to `#macos`.
// It does not tell X11 from Wayland, as browsers do not.
const platform = navigator.userAgentData?.platform ?? navigator.platform;
const isPhone = /Android/u.test(navigator.userAgent);

if (!isPhone && location.hash === "") {
  if (platform.startsWith("Win")) {
    location.replace("/windows/");
  } else if (platform.startsWith("Linux")) {
    location.replace("/linux-wayland/");
  }
}
