/**
 * Client OVH SMS sans dépendance serveur (testable). Voir ovh.ts pour l'entrée
 * « server-only » utilisée par l'application.
 *
 * Signature OVH (https://github.com/ovh/node-ovh) :
 *   X-Ovh-Signature = "$1$" + sha1_hex(
 *     appSecret + "+" + consumerKey + "+" + METHOD + "+" + urlComplète + "+" + corps + "+" + timestamp)
 * où urlComplète est l'URL absolue (endpoint compris, ex. https://eu.api.ovh.com/1.0/sms/xxx/jobs),
 * corps le JSON exact envoyé ("" pour un GET) et timestamp celui de l'en-tête X-Ovh-Timestamp
 * (secondes, aligné sur l'horloge OVH via GET /auth/time, qui est publique).
 */
import { createHash } from "node:crypto";
import { maskPhone, toGsmText } from "./gsm";

export type OvhConfig = {
  endpoint: string;
  appKey: string;
  appSecret: string;
  consumerKey: string;
  serviceName: string;
};

export type FetchLike = (url: string, init?: RequestInit) => Promise<Response>;

export type OvhDeps = {
  fetch?: FetchLike;
  now?: () => number; // ms
  timeoutMs?: number;
  config?: OvhConfig | null;
};

export type OvhSendResult =
  | { ok: true; ids: number[]; creditsUsed: number; invalidReceivers: string[] }
  | { ok: false; error: string; uncertain?: boolean };

export const DEFAULT_ENDPOINT = "https://eu.api.ovh.com/1.0";

export function readOvhConfig(env: Record<string, string | undefined> = process.env): OvhConfig | null {
  const appKey = env.OVH_SMS_APP_KEY?.trim();
  const appSecret = env.OVH_SMS_APP_SECRET?.trim();
  const consumerKey = env.OVH_SMS_CONSUMER_KEY?.trim();
  const serviceName = env.OVH_SMS_SERVICE_NAME?.trim();
  if (!appKey || !appSecret || !consumerKey || !serviceName) return null;
  const endpoint = (env.OVH_SMS_ENDPOINT?.trim() || DEFAULT_ENDPOINT).replace(/\/+$/, "");
  return { endpoint, appKey, appSecret, consumerKey, serviceName };
}

export function ovhSignature(p: {
  appSecret: string;
  consumerKey: string;
  method: string;
  url: string;
  body: string;
  timestamp: number | string;
}): string {
  const raw = [p.appSecret, p.consumerKey, p.method, p.url, p.body, String(p.timestamp)].join("+");
  return "$1$" + createHash("sha1").update(raw).digest("hex");
}

const CLOCK_TTL_MS = 10 * 60 * 1000;
let clock: { delta: number; fetchedAt: number } | null = null;
export function resetOvhClockCache(): void {
  clock = null;
}

async function timestampSec(cfg: OvhConfig, f: FetchLike, now: () => number, timeoutMs: number): Promise<number> {
  const nowMs = now();
  if (!clock || nowMs - clock.fetchedAt > CLOCK_TTL_MS) {
    const ctrl = new AbortController();
    const t = setTimeout(() => ctrl.abort(), timeoutMs);
    try {
      const res = await f(cfg.endpoint + "/auth/time", { method: "GET", signal: ctrl.signal });
      const server = Number(await res.text());
      clock =
        res.ok && Number.isFinite(server) && server > 0
          ? { delta: server - Math.round(nowMs / 1000), fetchedAt: nowMs }
          : null;
    } catch {
      clock = null; // échec : pas de cache, on réessaiera au prochain appel
    } finally {
      clearTimeout(t);
    }
  }
  return Math.round(nowMs / 1000) + (clock?.delta ?? 0);
}

type CallResult = { status: number; json: unknown; bodyFailed: boolean };

async function signedCall(
  cfg: OvhConfig,
  method: "GET" | "POST",
  path: string,
  bodyObj: unknown,
  deps: OvhDeps,
): Promise<CallResult> {
  const f = deps.fetch ?? (globalThis.fetch as FetchLike);
  const now = deps.now ?? Date.now;
  const timeoutMs = deps.timeoutMs ?? 10_000;
  const url = cfg.endpoint + path;
  const body = bodyObj === undefined ? "" : JSON.stringify(bodyObj);
  const ts = await timestampSec(cfg, f, now, timeoutMs);
  const headers: Record<string, string> = {
    "X-Ovh-Application": cfg.appKey,
    "X-Ovh-Consumer": cfg.consumerKey,
    "X-Ovh-Timestamp": String(ts),
    "X-Ovh-Signature": ovhSignature({
      appSecret: cfg.appSecret,
      consumerKey: cfg.consumerKey,
      method,
      url,
      body,
      timestamp: ts,
    }),
  };
  if (body) headers["Content-Type"] = "application/json";
  // Un seul délai couvre la requête ET la lecture du corps.
  const ctrl = new AbortController();
  const timer = setTimeout(() => ctrl.abort(), timeoutMs);
  try {
    const res = await f(url, { method, headers, body: body || undefined, signal: ctrl.signal });
    let json: unknown = null;
    let bodyFailed = false;
    try {
      json = await res.json();
    } catch {
      bodyFailed = true;
      if (ctrl.signal.aborted) throw Object.assign(new Error("aborted"), { name: "AbortError" });
    }
    if ((res.status === 401 || res.status === 403) && /timestamp|signature/i.test(JSON.stringify(json ?? ""))) {
      clock = null; // horloge probablement décalée : resynchroniser au prochain appel
    }
    return { status: res.status, json, bodyFailed };
  } finally {
    clearTimeout(timer);
  }
}

/** Masque toute suite de 6 chiffres ou plus (numéros de téléphone, identifiants). */
export function maskLongDigits(text: string): string {
  return text.replace(/\+?\d(?:[ .-]?\d){5,}/g, "••••");
}

function errorMessage(status: number, json: unknown): string {
  const msg =
    json && typeof json === "object" && "message" in json && typeof (json as { message: unknown }).message === "string"
      ? (json as { message: string }).message
      : "";
  return maskLongDigits(`OVH HTTP ${status}${msg ? ` : ${msg.slice(0, 200)}` : ""}`);
}

export async function sendOvhSmsCore(
  input: { sender: string; receivers: string[]; message: string },
  deps: OvhDeps = {},
): Promise<OvhSendResult> {
  const cfg = deps.config === undefined ? readOvhConfig() : deps.config;
  if (!cfg) return { ok: false, error: "OVH SMS non configuré" };
  if (input.receivers.length === 0) return { ok: false, error: "Aucun destinataire" };
  try {
    const { status, json, bodyFailed } = await signedCall(
      cfg,
      "POST",
      `/sms/${encodeURIComponent(cfg.serviceName)}/jobs`,
      {
        sender: input.sender,
        receivers: input.receivers,
        message: toGsmText(input.message),
        noStopClause: true,
        priority: "high",
        senderForResponse: false,
        coding: "7bit",
      },
      deps,
    );
    if (status < 200 || status >= 300) return { ok: false, error: errorMessage(status, json) };
    if (bodyFailed) {
      return { ok: false, uncertain: true, error: "OVH : réponse illisible, l'envoi est incertain" };
    }
    const j = (json ?? {}) as { ids?: unknown; totalCreditsRemoved?: unknown; invalidReceivers?: unknown };
    return {
      ok: true,
      ids: Array.isArray(j.ids) ? j.ids.filter((x): x is number => typeof x === "number") : [],
      creditsUsed: typeof j.totalCreditsRemoved === "number" ? j.totalCreditsRemoved : 0,
      invalidReceivers: Array.isArray(j.invalidReceivers)
        ? j.invalidReceivers.filter((x): x is string => typeof x === "string").map((n) => maskPhone(n))
        : [],
    };
  } catch (e) {
    if (e instanceof Error && e.name === "AbortError") {
      return { ok: false, uncertain: true, error: "OVH : délai dépassé, l'envoi est incertain (le SMS est peut-être parti)" };
    }
    return { ok: false, error: "OVH : erreur réseau" };
  }
}

export async function getOvhSmsCreditsCore(deps: OvhDeps = {}): Promise<number | null> {
  const cfg = deps.config === undefined ? readOvhConfig() : deps.config;
  if (!cfg) return null;
  try {
    const { status, json } = await signedCall(cfg, "GET", `/sms/${encodeURIComponent(cfg.serviceName)}`, undefined, deps);
    if (status < 200 || status >= 300) return null;
    const c = (json as { creditsLeft?: unknown } | null)?.creditsLeft;
    return typeof c === "number" ? c : null;
  } catch {
    return null;
  }
}
