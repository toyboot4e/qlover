// How the guests of `meadow.js` move, in pixels, seconds and radians.
const margin = 60;
// Where a guest stands, and how it comes up out of the ground and goes back.
const ground = { height: 5, depth: 44, seconds: 0.9, stays: 13 };
// The middle of a picture from its bottom.
const onGround = 0.42;
const vary = { least: 0.75, more: 0.5 };
// How many there are at once.
const room = 4;

// The bobs are how far and how fast they hop.
const guests = new Map([
  ["🐿️", { size: 34, speed: 48, bob: 11, beat: 5, tilt: 0.08 }],
  ["🐇", { size: 38, speed: 62, bob: 20, beat: 4, tilt: 0.1 }],
  ["🦔", { size: 32, speed: 16, bob: 1, beat: 6, tilt: 0.03 }],
  ["🐢", { size: 34, speed: 8, bob: 0, beat: 2, tilt: 0.03 }],
]);

// Starts a guest at a place from the left of the field, 0, to its right, 1.
function settle(place, born) {
  return {
    picture: guestPictures[Math.floor(Math.random() * guestPictures.length)],
    place,
    born,
    isRightward: Math.random() < 1 / 2,
    pace: vary.least + Math.random() * vary.more,
  };
}

export const guestPictures = [...guests.keys()];

// Starts a guest, if `present` leaves room for it.
export function startGuest(present, born) {
  if (present.length >= room) {
    return [];
  }
  return [settle(Math.random(), born)];
}

// Starts many at once, all over the field.
export function startCrowd(count, born) {
  return Array.from({ length: count }, (_, index) => settle((index + Math.random()) / count, born));
}

// Returns where a guest is, or `undefined` once it has left.
export function guestAt({ picture, place, isRightward, pace }, age, width) {
  const { size, speed, bob, beat, tilt } = guests.get(picture);
  let ahead = -1;
  if (isRightward) {
    ahead = 1;
  }
  const x = place * width + ahead * speed * pace * age;
  if (x < -margin || x > width + margin || age > ground.stays) {
    return;
  }
  const swing = Math.sin(age * beat * pace);
  const shown = Math.min(age, ground.stays - age) / ground.seconds;
  const height =
    ground.height + size * onGround + Math.abs(swing) * bob - ground.depth * Math.max(1 - shown, 0);
  return { x, height, size, turn: swing * tilt, isMirrored: isRightward };
}
