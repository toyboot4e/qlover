export interface Feedback {
  kind: "bug" | "idea";
  message: string;
  name: string;
  email: string | null;
  version: string | null;
  doctor: string | null;
}

/** Length of 100 characters that take two units each in JavaScript, as emoji do. */
const MAX_NAME = 200;

/** Longest address that mail servers take. */
const MAX_EMAIL = 254;

const MAX_VERSION = 64;

/** Returns a text without the space around it, `null` if it is left out or empty, or `undefined` if it is invalid. */
function optionalText(value: unknown, max = Number.POSITIVE_INFINITY): string | null | undefined {
  if (value === undefined || value === null) {
    return null;
  }
  if (typeof value !== "string" || value.length > max) {
    return;
  }
  const text = value.trim();
  return text === "" ? null : text;
}

function parseJson(text: string): unknown {
  try {
    return JSON.parse(text);
  } catch {
    return null;
  }
}

/** Returns the feedback in a JSON text, or `null` if it is not valid. */
export function parseFeedback(text: string): Feedback | null {
  const json = parseJson(text);
  if (typeof json !== "object" || json === null) {
    return null;
  }
  const fields = new Map<string, unknown>(Object.entries(json));
  const kind = fields.get("kind");
  const message = optionalText(fields.get("message"));
  const name = optionalText(fields.get("name"), MAX_NAME);
  const email = optionalText(fields.get("email"), MAX_EMAIL);
  const version = optionalText(fields.get("version"), MAX_VERSION);
  const doctor = optionalText(fields.get("doctor"));
  if (
    (kind !== "bug" && kind !== "idea") ||
    typeof message !== "string" ||
    typeof name !== "string" ||
    email === undefined ||
    version === undefined ||
    doctor === undefined
  ) {
    return null;
  }
  return { kind, message, name, email, version, doctor };
}
