import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import test, { beforeEach } from "node:test";
import { getOvhSmsCreditsCore, maskLongDigits, ovhSignature, readOvhConfig, resetOvhClockCache, sendOvhSmsCore, type OvhConfig } from "./ovh-core";

const cfg: OvhConfig = {
  endpoint: "https://eu.api.ovh.com/1.0",
  appKey: "AK",
  appSecret: "AS",
  consumerKey: "CK",
  serviceName: "sms-ab123-1",
};
const NOW = 1_700_000_000_000;
beforeEach(() => resetOvhClockCache());

type Call = { url: string; init: RequestInit };
function mockFetch(handler: (url: string, init: RequestInit) => Response | Promise<Response>) {
  const calls: Call[] = [];
  const fn = async (url: string, init?: RequestInit) => {
    calls.push({ url, init: init ?? {} });
    if (url.endsWith("/auth/time")) return new Response("1700000010", { status: 200 });
    return handler(url, init ?? {});
  };
  return { fn, calls };
}

test("signature : format $1$ + sha1 de la chaîne documentée", () => {
  const sig = ovhSignature({
    appSecret: "AS", consumerKey: "CK", method: "POST",
    url: "https://eu.api.ovh.com/1.0/sms/x/jobs", body: '{"a":1}', timestamp: 1700000010,
  });
  const expected = "$1$" + createHash("sha1").update('AS+CK+POST+https://eu.api.ovh.com/1.0/sms/x/jobs+{"a":1}+1700000010').digest("hex");
  assert.equal(sig, expected);
  assert.match(sig, /^\$1\$[0-9a-f]{40}$/);
});

test("envoi : corps, en-têtes, décalage d'horloge, GSM", async () => {
  const m = mockFetch(() => Response.json({ ids: [42], totalCreditsRemoved: 1, invalidReceivers: [] }));
  const r = await sendOvhSmsCore(
    { sender: "SCOLIA", receivers: ["+33612345678"], message: "Élève à l’heure ê" },
    { config: cfg, fetch: m.fn, now: () => NOW },
  );
  assert.deepEqual(r, { ok: true, ids: [42], creditsUsed: 1, invalidReceivers: [] });
  const post = m.calls.find((c) => c.init.method === "POST")!;
  assert.equal(post.url, "https://eu.api.ovh.com/1.0/sms/sms-ab123-1/jobs");
  const body = String(post.init.body);
  assert.deepEqual(JSON.parse(body), {
    sender: "SCOLIA", receivers: ["+33612345678"], message: "Élève à l'heure e",
    noStopClause: true, priority: "high", senderForResponse: false, coding: "7bit",
  });
  const h = post.init.headers as Record<string, string>;
  assert.equal(h["X-Ovh-Application"], "AK");
  assert.equal(h["X-Ovh-Consumer"], "CK");
  assert.equal(h["X-Ovh-Timestamp"], "1700000010");
  assert.equal(h["X-Ovh-Signature"], ovhSignature({ appSecret: "AS", consumerKey: "CK", method: "POST", url: post.url, body, timestamp: 1700000010 }));
});

test("erreur HTTP : ok false, pas d'exception, pas de secret", async () => {
  const m = mockFetch(() => Response.json({ message: "This call has not been granted" }, { status: 403 }));
  const r = await sendOvhSmsCore({ sender: "S", receivers: ["+33612345678"], message: "x" }, { config: cfg, fetch: m.fn, now: () => NOW });
  assert.equal(r.ok, false);
  if (!r.ok) {
    assert.match(r.error, /403/);
    assert.ok(!r.error.includes("AS") || !r.error.includes("CK"));
  }
});

test("timeout : abandon propre", async () => {
  const f = async (url: string, init?: RequestInit) => {
    if (url.endsWith("/auth/time")) return new Response("1700000010");
    return new Promise<Response>((_, rej) => {
      init?.signal?.addEventListener("abort", () => rej(Object.assign(new Error("aborted"), { name: "AbortError" })));
    });
  };
  const r = await sendOvhSmsCore({ sender: "S", receivers: ["+33612345678"], message: "x" }, { config: cfg, fetch: f, now: () => NOW, timeoutMs: 20 });
  assert.equal(r.ok, false);
  assert.equal(!r.ok && r.uncertain, true);
});

test("non configuré et crédits", async () => {
  assert.equal(readOvhConfig({}), null);
  assert.equal(readOvhConfig({ OVH_SMS_APP_KEY: "a", OVH_SMS_APP_SECRET: "b", OVH_SMS_CONSUMER_KEY: "c", OVH_SMS_SERVICE_NAME: "d" })?.endpoint, "https://eu.api.ovh.com/1.0");
  const r = await sendOvhSmsCore({ sender: "S", receivers: ["+33612345678"], message: "x" }, { config: null });
  assert.equal(r.ok, false);
  const m = mockFetch(() => Response.json({ creditsLeft: 120 }));
  assert.equal(await getOvhSmsCreditsCore({ config: cfg, fetch: m.fn, now: () => NOW }), 120);
  const bad = mockFetch(() => new Response("x", { status: 500 }));
  resetOvhClockCache();
  assert.equal(await getOvhSmsCreditsCore({ config: cfg, fetch: bad.fn, now: () => NOW }), null);
});

const msg = { sender: "SCOLIA", receivers: ["+33612345678"], message: "x" };

test("horloge : échec de /auth/time non mis en cache, rafraîchi après 10 min, invalidé sur 403 signature", async () => {
  let timeCalls = 0;
  let failTime = true;
  let t = NOW;
  const stamps: string[] = [];
  const f = async (url: string, init?: RequestInit) => {
    if (url.endsWith("/auth/time")) {
      timeCalls++;
      return failTime ? new Response("err", { status: 500 }) : new Response("1700000010");
    }
    stamps.push((init!.headers as Record<string, string>)["X-Ovh-Timestamp"]);
    return Response.json({ ids: [1] });
  };
  const deps = { config: cfg, fetch: f, now: () => t };
  await sendOvhSmsCore(msg, deps);
  assert.equal(stamps.at(-1), "1700000000"); // sans décalage
  failTime = false;
  await sendOvhSmsCore(msg, deps);
  assert.equal(timeCalls, 2); // l'échec n'a pas été mis en cache
  assert.equal(stamps.at(-1), "1700000010");
  await sendOvhSmsCore(msg, deps);
  assert.equal(timeCalls, 2); // en cache
  t += 11 * 60 * 1000;
  await sendOvhSmsCore(msg, deps);
  assert.equal(timeCalls, 3); // rafraîchi après 10 min
  // 403 « Invalid signature » : invalide le cache
  const f2 = async (url: string) => {
    if (url.endsWith("/auth/time")) { timeCalls++; return new Response("1700000010"); }
    return Response.json({ message: "Invalid signature" }, { status: 403 });
  };
  await sendOvhSmsCore(msg, { config: cfg, fetch: f2, now: () => t });
  const before = timeCalls;
  await sendOvhSmsCore(msg, { config: cfg, fetch: f2, now: () => t });
  assert.equal(timeCalls, before + 1);
});

test("timeout pendant la lecture du corps : statut incertain", async () => {
  const f = async (url: string, init?: RequestInit) => {
    if (url.endsWith("/auth/time")) return new Response("1700000010");
    const res = new Response("{}");
    (res as { json: () => Promise<unknown> }).json = () =>
      new Promise((_, rej) => init?.signal?.addEventListener("abort", () => rej(new Error("abort"))));
    return res;
  };
  const r = await sendOvhSmsCore(msg, { config: cfg, fetch: f, now: () => NOW, timeoutMs: 20 });
  assert.equal(r.ok, false);
  assert.equal(!r.ok && r.uncertain, true);
});

test("timeout avant réponse : incertain ; erreur réseau franche : non incertain", async () => {
  const f = async (url: string, init?: RequestInit) => {
    if (url.endsWith("/auth/time")) return new Response("1700000010");
    return new Promise<Response>((_, rej) =>
      init?.signal?.addEventListener("abort", () => rej(Object.assign(new Error("a"), { name: "AbortError" }))));
  };
  const r = await sendOvhSmsCore(msg, { config: cfg, fetch: f, now: () => NOW, timeoutMs: 20 });
  assert.equal(!r.ok && r.uncertain, true);
  const g = async (url: string) => {
    if (url.endsWith("/auth/time")) return new Response("1700000010");
    throw new TypeError("fetch failed");
  };
  const r2 = await sendOvhSmsCore(msg, { config: cfg, fetch: g, now: () => NOW });
  assert.equal(!r2.ok && r2.uncertain, undefined);
});

test("messages d'erreur : suites de 6 chiffres masquées", async () => {
  assert.equal(maskLongDigits("numéro 0612345678 et +33 6 12 34 56 78 id 12345, 123456"), "numéro •••• et •••• id 12345, ••••");
  const m = mockFetch(() => Response.json({ message: "Invalid receiver +33612345678" }, { status: 400 }));
  const r = await sendOvhSmsCore(msg, { config: cfg, fetch: m.fn, now: () => NOW });
  assert.ok(!r.ok && !/\d{6}/.test(r.error));
});
