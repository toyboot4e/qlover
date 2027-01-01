// Opens the instructions for the platform of the visitor, unless they chose those of macOS here.
// It does not tell X11 from Wayland, as browsers do not.
const platform = navigator.userAgentData?.platform ?? navigator.platform;
const isPhone = /Android/u.test(navigator.userAgent);
const isFromHere = document.referrer.startsWith(`${location.origin}/`);

if (!(isPhone || isFromHere) && location.hash === "") {
  if (platform.startsWith("Win")) {
    location.replace("/windows/");
  } else if (platform.startsWith("Linux")) {
    location.replace("/linux-wayland/");
  }
}
