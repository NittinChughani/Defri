import test from "node:test";
import assert from "node:assert/strict";
import { DatabaseSync } from "node:sqlite";
import worker, {
  Quota,
  answer,
  planner,
  speech,
  transcript,
} from "./worker.mjs";

test("PCM is preserved and only approved languages and lengths are accepted", () => {
  const bytes = Buffer.alloc(6400, 42);
  const data = Buffer.from(speech(bytes, "en").audio, "base64");
  assert.equal(data.readUInt32LE(24), 16000);
  assert.deepEqual(data.subarray(44), bytes);
  assert.equal(speech(bytes, "auto").language, undefined);
  assert.throws(() => speech(bytes, "de"));
  assert.throws(() => speech(Buffer.alloc(896002), "ur"));
  assert.throws(() => speech(Buffer.alloc(6401), "en"));
});
test("silence, uncertain speech and negative instructions", () => {
  assert.equal(
    transcript({ text: "open", segments: [{ no_speech_prob: 0.96 }] }),
    null,
  );
  assert.equal(
    transcript({ text: "minimize", segments: [{ avg_logprob: -1 }] }).review,
    true,
  );
  assert.equal(transcript({ text: "Do not close." }).text, "Do not close.");
});
test("numeric planner responses work and truncated replies stop", () => {
  assert.deepEqual(answer({ response: 2 }), { text: "2" });
  assert.equal(
    answer({ response: 2, choices: [{ finish_reason: "length" }] }),
    null,
  );
  assert.equal(answer({ response: { kind: "launch" } }), null);
  const base = {
    prompt: "minimize",
    labels: [],
    choices: ["1 minimize"],
    image: null,
  };
  assert.throws(() =>
    planner({ ...base, image: "https://example.org/image.png" }),
  );
  assert.throws(() => planner({ ...base, prompt: "x".repeat(15000) }));
  assert.ok(
    !planner({
      ...base,
      labels: ["adversarial label"],
    }).input.messages[0].content.includes("adversarial"),
  );
});
function coordinator() {
  const db = new DatabaseSync(":memory:");
  return new Quota({
    storage: {
      sql: {
        exec(q, ...args) {
          const rows = db.prepare(q).all(...args);
          return { one: () => rows[0], toArray: () => rows };
        },
      },
    },
  });
}
test("quota ties anonymous sessions to a client and enforces the global limit", async () => {
  const quota = coordinator();
  const check = (client, cost, token) =>
    quota.fetch({ json: async () => ({ client, cost, token }) });
  const key = (await (await check("a", 0)).json()).token;
  assert.equal((await check("b", 2, key)).status, 401);
  for (let i = 0; i < 7; i++)
    assert.equal((await check("a", 1000, key)).status, 204);
  const other = (await (await check("b", 0)).json()).token;
  assert.equal((await check("b", 1, other)).status, 429);
});
test("expired or missing sessions never reach inference", async () => {
  let called = 0;
  const quota = coordinator();
  const env = {
    QUOTA: {
      idFromName: () => 1,
      get: () => ({
        fetch: (url, init) => quota.fetch(new Request(url, init)),
      }),
    },
    AI: {
      run() {
        called++;
      },
    },
  };
  for (const token of ["", "a".repeat(36)]) {
    const res = await worker.fetch(
      new Request("https://defri.test/speech?lang=en", {
        method: "POST",
        headers: {
          "CF-Connecting-IP": "192.0.2.1",
          "Content-Length": "6400",
          Authorization: "Bearer " + token,
        },
        body: new Uint8Array(6400),
      }),
      env,
    );
    assert.equal(res.status, 401);
  }
  assert.equal(called, 0);
});
