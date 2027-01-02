import { env } from "cloudflare:workers";
import { type Feedback, parseFeedback } from "./feedback.ts";

// With `DAYS_KEPT`, this keeps a flood below the 500 MB of a free database.
export const MAX_BODY = 24 * 1024;
export const MAX_PER_DAY = 100;
export const DAYS_KEPT = 180;

/** Reads a body, or returns `null` once it is too long, as its declared length may be a lie. */
async function readBody(request: Request): Promise<string | null> {
  const decoder = new TextDecoder();
  let text = "";
  let size = 0;
  for await (const chunk of request.body ?? []) {
    size += chunk.byteLength;
    if (size > MAX_BODY) {
      return null;
    }
    text += decoder.decode(chunk, { stream: true });
  }
  return text + decoder.decode();
}

/** Stores feedback unless the day is full, in one statement so that requests cannot race. */
async function store({ kind, message, name, email, version, doctor }: Feedback): Promise<boolean> {
  const { meta } = await env.DB.prepare(
    `INSERT INTO feedback (kind, message, name, email, version, doctor)
     SELECT ?1, ?2, ?3, ?4, ?5, ?6
     WHERE (
       SELECT count(*) FROM feedback
       WHERE received_at > strftime('%Y-%m-%dT%H:%M:%SZ', 'now', '-1 day')
     ) < ?7`,
  )
    .bind(kind, message, name, email, version, doctor, MAX_PER_DAY)
    .run();
  return meta.changes > 0;
}

function answer(status: number): Response {
  return new Response(null, { status });
}

export default {
  async fetch(request): Promise<Response> {
    if (new URL(request.url).pathname !== "/") {
      return answer(404);
    }
    if (request.method !== "POST") {
      return answer(405);
    }
    // Web pages cannot send this type to another site without asking first, which fails here.
    if (request.headers.get("content-type") !== "application/json") {
      return answer(415);
    }
    const sender = request.headers.get("cf-connecting-ip") ?? "unknown";
    const { success } = await env.SENDER_LIMIT.limit({ key: sender });
    if (!success) {
      return answer(429);
    }
    const body = await readBody(request);
    if (body === null) {
      return answer(413);
    }
    const feedback = parseFeedback(body);
    if (feedback === null) {
      return answer(400);
    }
    return answer((await store(feedback)) ? 204 : 503);
  },

  async scheduled(): Promise<void> {
    await env.DB.prepare(
      "DELETE FROM feedback WHERE received_at < strftime('%Y-%m-%dT%H:%M:%SZ', 'now', ?1)",
    )
      .bind(`-${DAYS_KEPT} days`)
      .run();
  },
} satisfies ExportedHandler;
