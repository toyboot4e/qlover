import { applyD1Migrations, type D1Migration } from "cloudflare:test";
import { env, exports } from "cloudflare:workers";
import { beforeEach, expect, inject, it } from "vitest";
import worker, { DAYS_KEPT, MAX_BODY, MAX_PER_DAY } from "../src/index.ts";

declare module "vitest" {
  interface ProvidedContext {
    migrations: D1Migration[];
  }
}

const IDEA = { kind: "idea", message: "More clovers", name: "Ada" };
const URL = "https://feedback.example/";

let senders = 0;

/** Sends a body, each from another address unless one is given. */
function send(body: string, headers: Record<string, string> = {}): Promise<Response> {
  senders += 1;
  return exports.default.fetch(URL, {
    method: "POST",
    headers: {
      "content-type": "application/json",
      "cf-connecting-ip": `sender-${senders}`,
      ...headers,
    },
    body,
  });
}

async function rows(): Promise<Record<string, unknown>[]> {
  return (await env.DB.prepare("SELECT * FROM feedback ORDER BY id").all()).results;
}

async function fill(count: number, age: string): Promise<void> {
  await env.DB.prepare(
    `WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < ?1)
     INSERT INTO feedback (received_at, kind, message, name)
     SELECT strftime('%Y-%m-%dT%H:%M:%SZ', 'now', ?2), 'bug', 'old', 'Ada' FROM n`,
  )
    .bind(count, age)
    .run();
}

beforeEach(async () => {
  await applyD1Migrations(env.DB, inject("migrations"));
  await env.DB.exec("DELETE FROM feedback");
});

it("stores what it receives, and nothing about the sender", async () => {
  const bug = {
    kind: "bug",
    message: " '); DROP TABLE feedback; -- ",
    name: "Ada",
    email: "a@b.example",
    version: "0.1.0",
    doctor: "ok",
  };
  expect((await send(JSON.stringify(bug), { "cf-connecting-ip": "192.0.2.7" })).status).toBe(204);
  const [row, ...others] = await rows();
  expect(others).toEqual([]);
  expect(row).toMatchObject({ ...bug, message: bug.message.trim() });
  expect(JSON.stringify(row)).not.toContain("192.0.2.7");
});

it("takes feedback without the optional fields", async () => {
  expect((await send(JSON.stringify({ ...IDEA, email: " " }))).status).toBe(204);
  expect(await rows()).toMatchObject([{ ...IDEA, email: null, version: null, doctor: null }]);
});

it.each([
  "",
  "null",
  "[]",
  "{",
  JSON.stringify({ ...IDEA, message: undefined }),
  JSON.stringify({ ...IDEA, name: undefined }),
  JSON.stringify({ ...IDEA, name: " " }),
  JSON.stringify({ ...IDEA, message: " \n" }),
  JSON.stringify({ ...IDEA, message: 1 }),
  JSON.stringify({ ...IDEA, kind: "other" }),
  JSON.stringify({ ...IDEA, doctor: {} }),
  JSON.stringify({ ...IDEA, name: "a".repeat(201) }),
  JSON.stringify({ ...IDEA, email: "a".repeat(255) }),
  JSON.stringify({ ...IDEA, version: "1".repeat(65) }),
])("refuses %j", async (body) => {
  expect((await send(body)).status).toBe(400);
  expect(await rows()).toEqual([]);
});

it("refuses a body that is one byte too long", async () => {
  const empty = JSON.stringify({ ...IDEA, message: "" }).length;
  const body = (size: number): string =>
    JSON.stringify({ ...IDEA, message: "a".repeat(size - empty) });
  expect((await send(body(MAX_BODY))).status).toBe(204);
  expect((await send(body(MAX_BODY + 1))).status).toBe(413);
});

it("refuses other requests", async () => {
  expect((await exports.default.fetch(URL)).status).toBe(405);
  expect((await exports.default.fetch(`${URL}all`)).status).toBe(404);
  expect((await send(JSON.stringify(IDEA), { "content-type": "text/plain" })).status).toBe(415);
  expect(await rows()).toEqual([]);
});

it("limits one sender without limiting others", async () => {
  const headers = { "cf-connecting-ip": "busy" };
  const statuses: number[] = [];
  for (let i = 0; i < 4; i += 1) {
    statuses.push((await send(JSON.stringify(IDEA), headers)).status);
  }
  expect(statuses).toEqual([204, 204, 204, 429]);
  expect((await send(JSON.stringify(IDEA))).status).toBe(204);
});

it("stops once the day is full, and goes on after it", async () => {
  await fill(MAX_PER_DAY, "-25 hours");
  await fill(MAX_PER_DAY - 1, "-23 hours");
  expect((await send(JSON.stringify(IDEA))).status).toBe(204);
  expect((await send(JSON.stringify(IDEA))).status).toBe(503);
});

it("deletes only what is too old", async () => {
  await fill(2, `-${DAYS_KEPT + 1} days`);
  await fill(1, `-${DAYS_KEPT - 1} days`);
  await worker.scheduled();
  expect(await rows()).toHaveLength(1);
});
