// What jumps out of the clovers of `ripple.js`: the keys of a stroke, and guests.
const letters = "# S T K P W H R A O * E U F B L G D Z".split(" ");
const guests = ["🐤", "🐝", "🐞", "🦋", "🐛", "🐌", "💡"];
const rareGuest = "🍀";
// Of the guests.
const rareChance = 0.05;
// The key that a letter is on.
const keyPart = 0.8;
const keyCorner = 11;
const keyColor = "rgb(20 128 100)";
const keyInk = "rgb(255 255 255)";
const leaperTexels = 64;
// How much of its place a picture takes.
const picturePart = 0.9;

export const pictures = [...letters, ...guests, rareGuest];

// The pictures side by side, which every jump shows one of.
export function drawPictures() {
  const context = document.createElement("canvas").getContext("2d");
  context.canvas.width = leaperTexels * pictures.length;
  context.canvas.height = leaperTexels;
  context.textAlign = "center";
  context.textBaseline = "middle";
  const edge = (leaperTexels * (1 - keyPart)) / 2;
  const keySize = leaperTexels * keyPart;
  for (const [index, picture] of pictures.entries()) {
    const left = index * leaperTexels;
    context.font = `${leaperTexels * picturePart}px system-ui, sans-serif`;
    if (letters.includes(picture)) {
      context.fillStyle = keyColor;
      context.beginPath();
      context.roundRect(left + edge, edge, keySize, keySize, keyCorner);
      context.fill();
      context.fillStyle = keyInk;
      context.font = `800 ${keySize * keyPart}px system-ui, sans-serif`;
    }
    context.fillText(picture, left + leaperTexels / 2, leaperTexels / 2);
  }
  return context.canvas;
}

// Picks a picture that is not a key.
export function invite() {
  if (Math.random() < rareChance) {
    return pictures.indexOf(rareGuest);
  }
  return pictures.indexOf(guests[Math.floor(Math.random() * guests.length)]);
}
