// How the guests of `meadow.js` move, in pixels, seconds and radians.
const margin = 60;
// Where the middle of a guest on the ground is, and how it comes up and goes down.
const ground = { height: 5, depth: 44, seconds: 0.9, stays: 13 };
// The middle of a picture from its bottom.
const onGround = 0.42;
const takeOff = 1.1;
const vary = { least: 0.75, more: 0.5 };
// How many there are at once of those that fly, and of those that do not.
const room = { flying: 5, walking: 3 };

// The bobs are how far and how fast they go up and down.
const guests = new Map([
  ["🕊️", { size: 44, flies: true, speed: 110, height: 190, bob: 12, beat: 2, tilt: 0.1 }],
  ["🍃", { size: 26, flies: true, speed: 48, height: 120, bob: 24, beat: 1.4, tilt: 0.5 }],
  // Goes up instead of away.
  ["🎈", { size: 42, flies: true, speed: 9, climb: 46, height: 0, bob: 3, beat: 1.1, tilt: 0.09 }],
  ["🐿️", { size: 34, flies: false, speed: 48, bob: 11, beat: 5, tilt: 0.08 }],
  ["🐇", { size: 38, flies: false, speed: 62, bob: 20, beat: 4, tilt: 0.1 }],
  ["🦔", { size: 32, flies: false, speed: 16, bob: 1, beat: 6, tilt: 0.03 }],
  ["🐢", { size: 34, flies: false, speed: 8, bob: 0, beat: 2, tilt: 0.03 }],
]);

function pick(pictures) {
  return pictures[Math.floor(Math.random() * pictures.length)];
}

// Starts a guest at a place from the left of the field, 0, to its right, 1.
function settle(picture, place, born) {
  return {
    picture,
    place,
    born,
    isRightward: Math.random() < 1 / 2,
    pace: vary.least + Math.random() * vary.more,
  };
}

export const guestPictures = [...guests.keys()];

// Starts a guest that `present` has room for, if the one that comes up has any.
export function startGuest(present, born) {
  const picture = pick(guestPictures);
  const { flies } = guests.get(picture);
  const alike = present.filter((guest) => guests.get(guest.picture).flies === flies).length;
  if ((flies && alike >= room.flying) || (!flies && alike >= room.walking)) {
    return [];
  }
  return [settle(picture, Math.random(), born)];
}

// Starts many that fly away at once.
export function startFlock(count, born) {
  const flying = guestPictures.filter((picture) => guests.get(picture).flies);
  return Array.from({ length: count }, (_, index) =>
    settle(pick(flying), (index + Math.random()) / count, born),
  );
}

// Returns where a guest is, or `undefined` once it has left.
export function guestAt({ picture, place, isRightward, pace }, age, { width, height: sky }) {
  const { size, flies, speed, climb = 0, height: cruise, bob, beat, tilt } = guests.get(picture);
  let ahead = -1;
  if (isRightward) {
    ahead = 1;
  }
  const swing = Math.sin(age * beat * pace);
  const x = place * width + ahead * speed * pace * age;
  const low = ground.height + size * onGround;
  let height = low + Math.abs(swing) * bob;
  if (flies) {
    height = low + cruise * pace * (1 - Math.exp(-age / takeOff)) + swing * bob;
    height += climb * pace * age;
  }
  // Those on the ground come out of it, and go back.
  const shown = Math.min(age, ground.stays - age) / ground.seconds;
  if (!flies && shown < 1) {
    height -= ground.depth * (1 - shown);
  }
  const isOut = x < -margin || x > width + margin || height > sky + margin;
  if (isOut || (!flies && age > ground.stays)) {
    return;
  }
  return { x, height, size, turn: swing * tilt, isMirrored: isRightward };
}
