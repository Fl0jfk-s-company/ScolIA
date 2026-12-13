/**
 * Partenariats — règles du parcours (pures, testables) et jetons des liens personnels.
 * Serveur uniquement (node:crypto). Seule l’empreinte d’un secret est stockée.
 */
import { createHash, randomBytes, timingSafeEqual } from "node:crypto";
import type { PartenariatEtapeState, PartenariatInscriptionStatus } from "@/app/lib/partenariats-types";

const UUID_RE = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i;
const SECRET_RE = /^[A-Za-z0-9_-]{43}$/;
/**
 * Chaque e-mail à une famille porte un lien neuf (le secret n’est jamais stocké) :
 * on garde assez d’empreintes pour qu’un lien reçu une année reste valable.
 */
export const MAX_FAMILY_HASHES = 60;

export type TokenKind = "famille" | "partenaire";

export function generateSecret(): string {
  return randomBytes(32).toString("base64url");
}

export function hashSecret(kind: TokenKind, secret: string): string {
  return createHash("sha256").update(`partenariat-${kind}:${secret}`, "utf8").digest("hex");
}

/** Jeton du lien : `<id>.<secret>` (id = inscription ou offre). */
export function buildToken(id: string, secret: string): string {
  return `${id}.${secret}`;
}

export function parseToken(token: string | null | undefined): { id: string; secret: string } | null {
  const raw = String(token || "").trim();
  if (!raw || raw.length > 120) return null;
  const dot = raw.indexOf(".");
  if (dot < 0) return null;
  const id = raw.slice(0, dot);
  const secret = raw.slice(dot + 1);
  if (!UUID_RE.test(id) || !SECRET_RE.test(secret)) return null;
  return { id: id.toLowerCase(), secret };
}

function safeEqualHex(a: string, b: string): boolean {
  const ba = Buffer.from(a, "hex");
  const bb = Buffer.from(b, "hex");
  return ba.length === bb.length && ba.length > 0 && timingSafeEqual(ba, bb);
}

/** Comparaison en temps constant contre toutes les empreintes connues. */
export function verifySecret(kind: TokenKind, hashes: Array<string | null | undefined>, secret: string): boolean {
  if (!SECRET_RE.test(secret)) return false;
  const h = hashSecret(kind, secret);
  let ok = false;
  for (const stored of hashes) {
    if (stored && safeEqualHex(stored, h)) ok = true;
  }
  return ok;
}

/** Ajoute une empreinte en gardant les plus récentes : les liens déjà envoyés restent valables. */
export function addFamilyHash(hashes: string[] | null | undefined, newHash: string): string[] {
  return [...(hashes || []).filter((h) => h !== newHash), newHash].slice(-MAX_FAMILY_HASHES);
}

/**
 * Message d’erreur renvoyé à un visiteur sans compte : les messages métier passent,
 * une erreur technique (requête SQL, paramètres…) devient un message générique.
 */
export function publicErrorMessage(e: unknown, fallback = "Action impossible pour le moment."): string {
  const msg = e instanceof Error ? e.message : "";
  if (!msg || msg.length > 200) return fallback;
  if (/failed query|select |insert |update |delete |params|relation |column |constraint|ECONN|timeout/i.test(msg)) {
    return fallback;
  }
  return msg;
}

/* ─── Règles des créneaux ─── */

/** Statuts d’inscription qui occupent une place sur un créneau. */
export const OCCUPYING_STATUSES: PartenariatInscriptionStatus[] = ["soumise", "validee"];

/** Une famille peut choisir / changer / libérer un créneau tant qu’il reste au moins le délai. */
export function familyCanChange(startsAtIso: string, deadlineHours: number, now: Date = new Date()): boolean {
  const start = Date.parse(startsAtIso);
  if (!Number.isFinite(start)) return false;
  const hours = Math.max(0, deadlineHours);
  return start - now.getTime() >= hours * 3600 * 1000;
}

export type FamilyChooseCheck =
  | { ok: true }
  | { ok: false; reason: string };

/** Vérifie qu’une famille peut placer son enfant sur `target` (hors comptage des places, fait sous verrou). */
export function checkFamilyChoose(opts: {
  creneauxEnabled: boolean;
  inscriptionStatus: PartenariatInscriptionStatus;
  deadlineHours: number;
  target: { status: string; startsAt: string; offreId: string } | null;
  offreId: string;
  current: { id: string; status: string; startsAt: string } | null;
  targetId: string;
  now?: Date;
}): FamilyChooseCheck {
  const now = opts.now ?? new Date();
  if (!opts.creneauxEnabled) return { ok: false, reason: "Le choix des créneaux n’est pas ouvert." };
  if (opts.inscriptionStatus !== "validee") {
    return { ok: false, reason: "L’inscription doit d’abord être validée par l’établissement." };
  }
  if (!opts.target || opts.target.offreId !== opts.offreId || opts.target.status !== "ouvert") {
    return { ok: false, reason: "Ce créneau n’est plus disponible." };
  }
  if (opts.current && opts.current.id === opts.targetId) return { ok: false, reason: "C’est déjà votre créneau." };
  if (!familyCanChange(opts.target.startsAt, opts.deadlineHours, now)) {
    return { ok: false, reason: "Ce créneau est trop proche pour être choisi en ligne." };
  }
  if (
    opts.current &&
    opts.current.status === "ouvert" &&
    !familyCanChange(opts.current.startsAt, opts.deadlineHours, now)
  ) {
    return {
      ok: false,
      reason: "Votre créneau actuel est trop proche pour être changé en ligne. Contactez l’établissement.",
    };
  }
  return { ok: true };
}

/** État de chaque étape du calendrier : celles avant l’étape en cours sont passées. */
export function etapeStates(
  etapes: Array<{ id: string }>,
  currentEtapeId: string | null,
): PartenariatEtapeState[] {
  const idx = currentEtapeId ? etapes.findIndex((e) => e.id === currentEtapeId) : -1;
  return etapes.map((_, i) => (idx < 0 ? "a_venir" : i < idx ? "passee" : i === idx ? "en_cours" : "a_venir"));
}
