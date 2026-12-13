/**
 * Remplacements de surveillants — règles pures (sans base de données ni horloge cachée).
 */

export type CreneauInput = { debut: string; fin: string; mission?: string; lieu?: string };

export type DemandeStatut = "ouverte" | "pourvue" | "annulee" | "expiree";

export const MAX_CRENEAUX_PAR_DEMANDE = 12;

const HHMM_RE = /^([01]\d|2[0-3]):([0-5]\d)$/;
const DATE_RE = /^(\d{4})-(\d{2})-(\d{2})$/;

export function isValidHHMM(v: unknown): v is string {
  return typeof v === "string" && HHMM_RE.test(v);
}

/** Minutes depuis minuit, ou null si invalide. */
export function hhmmToMinutes(v: string): number | null {
  const m = HHMM_RE.exec(v);
  return m ? Number(m[1]) * 60 + Number(m[2]) : null;
}

export function isValidDateIso(v: unknown): v is string {
  if (typeof v !== "string") return false;
  const m = DATE_RE.exec(v);
  if (!m) return false;
  const d = new Date(Date.UTC(Number(m[1]), Number(m[2]) - 1, Number(m[3])));
  return d.getUTCFullYear() === Number(m[1]) && d.getUTCMonth() === Number(m[2]) - 1 && d.getUTCDate() === Number(m[3]);
}

/** Deux créneaux se chevauchent si les intervalles s'intersectent ; bout à bout autorisé. */
export function creneauxOverlap(a: Pick<CreneauInput, "debut" | "fin">, b: Pick<CreneauInput, "debut" | "fin">): boolean {
  const a0 = hhmmToMinutes(a.debut);
  const a1 = hhmmToMinutes(a.fin);
  const b0 = hhmmToMinutes(b.debut);
  const b1 = hhmmToMinutes(b.fin);
  if (a0 === null || a1 === null || b0 === null || b1 === null) return false;
  return a0 < b1 && b0 < a1;
}

/** Retourne un message d'erreur en français, ou null si les créneaux sont valides. */
export function validateCreneaux(creneaux: CreneauInput[]): string | null {
  if (!Array.isArray(creneaux) || creneaux.length === 0) return "Ajoutez au moins un créneau.";
  if (creneaux.length > MAX_CRENEAUX_PAR_DEMANDE) return `Pas plus de ${MAX_CRENEAUX_PAR_DEMANDE} créneaux par demande.`;
  for (const [i, c] of creneaux.entries()) {
    const n = i + 1;
    if (!isValidHHMM(c.debut) || !isValidHHMM(c.fin)) return `Créneau ${n} : heures invalides (format HH:MM).`;
    if ((hhmmToMinutes(c.debut) as number) >= (hhmmToMinutes(c.fin) as number)) {
      return `Créneau ${n} : l'heure de fin doit être après l'heure de début.`;
    }
  }
  for (let i = 0; i < creneaux.length; i++) {
    for (let j = i + 1; j < creneaux.length; j++) {
      if (creneauxOverlap(creneaux[i], creneaux[j])) return `Les créneaux ${i + 1} et ${j + 1} se chevauchent.`;
    }
  }
  return null;
}

const PARIS_TZ = "Europe/Paris";

/** Décalage de Paris par rapport à UTC (minutes) à un instant donné. */
function parisOffsetMinutes(at: Date): number {
  const parts = new Intl.DateTimeFormat("en-GB", {
    timeZone: PARIS_TZ,
    hourCycle: "h23",
    year: "numeric",
    month: "2-digit",
    day: "2-digit",
    hour: "2-digit",
    minute: "2-digit",
    second: "2-digit",
  }).formatToParts(at);
  const get = (t: string) => Number(parts.find((p) => p.type === t)?.value);
  const asUtc = Date.UTC(get("year"), get("month") - 1, get("day"), get("hour"), get("minute"), get("second"));
  return Math.round((asUtc - Math.floor(at.getTime() / 1000) * 1000) / 60000);
}

/** Dernière seconde (23:59:59) du jour AAAA-MM-JJ en heure de Paris, en instant absolu. */
export function endOfDayParis(dateIso: string): Date {
  const m = DATE_RE.exec(dateIso);
  if (!m) throw new Error("Date invalide.");
  const naive = Date.UTC(Number(m[1]), Number(m[2]) - 1, Number(m[3]), 23, 59, 59);
  let inst = new Date(naive - parisOffsetMinutes(new Date(naive)) * 60000);
  inst = new Date(naive - parisOffsetMinutes(inst) * 60000);
  return inst;
}

/** Expiration d'un lien : fin du jour de la demande (Paris), ou l'heure limite si elle est plus tôt. */
export function computeInvitationExpiry(dateIso: string, deadline?: Date | null): Date {
  const eod = endOfDayParis(dateIso);
  if (deadline && deadline.getTime() < eod.getTime()) return deadline;
  return eod;
}

export type CouvertureCreneau = "attribue" | "disponibles" | "aucun";

/** Couverture d'un créneau : attribué, des personnes sont disponibles, ou personne. */
export function couvertureCreneau(args: { disponibles: number; attribues: number }): CouvertureCreneau {
  if (args.attribues > 0) return "attribue";
  if (args.disponibles > 0) return "disponibles";
  return "aucun";
}

export type DemandeStatutInput = {
  statut: string;
  date: string;
  deadline?: Date | null;
  decidedAt?: Date | null;
};

/** Statut effectif : une demande ouverte dont l'échéance est passée est « expirée ». */
export function statutDerive(d: DemandeStatutInput, now: Date = new Date()): DemandeStatut {
  if (d.statut === "annulee") return "annulee";
  // Une décision partielle (decidedAt posé) laisse la demande ouverte : seul le statut « pourvue » compte.
  if (d.statut === "pourvue") return "pourvue";
  if (d.statut === "expiree") return "expiree";
  return computeInvitationExpiry(d.date, d.deadline).getTime() <= now.getTime() ? "expiree" : "ouverte";
}

/** Une demande accepte encore des réponses seulement si elle est ouverte (au sens dérivé). */
export function demandeAccepteReponses(d: DemandeStatutInput, now: Date = new Date()): boolean {
  return statutDerive(d, now) === "ouverte";
}

/** Un lien est utilisable s'il n'a pas expiré. */
export function invitationValide(expiresAt: Date, now: Date = new Date()): boolean {
  return expiresAt.getTime() > now.getTime();
}

/** Raison (français) pour laquelle une réponse est refusée, ou null si elle est possible. */
export function blocageReponse(
  d: DemandeStatutInput,
  invitation: { expiresAt: Date },
  now: Date = new Date(),
): string | null {
  const s = statutDerive(d, now);
  if (s === "annulee") return "Cette demande a été annulée.";
  if (s === "pourvue") return "Cette demande est déjà pourvue.";
  if (s === "expiree" || !invitationValide(invitation.expiresAt, now)) return "Ce lien a expiré.";
  return null;
}

/**
 * Raison (français) pour laquelle une décision est refusée, ou null si elle est possible.
 * L'heure limite ne bloque que les réponses : on peut décider jusqu'à la fin du jour de la demande (Paris).
 * `statut` est le statut enregistré (« ouverte » pour une échéance seulement dépassée).
 */
export function blocageDecision(d: { statut: string; date: string }, now: Date = new Date()): string | null {
  if (d.statut === "annulee") return "Cette demande a été annulée.";
  if (d.statut === "expiree" || endOfDayParis(d.date).getTime() <= now.getTime()) return "Cette demande a expiré.";
  return null;
}

/** La demande est complète quand chaque créneau a au moins une personne attribuée. */
export function demandeComplete(creneauIds: string[], creneauxAttribues: string[]): boolean {
  if (creneauIds.length === 0) return false;
  const att = new Set(creneauxAttribues);
  return creneauIds.every((id) => att.has(id));
}

/** Jeton d'invitation : exactement 22 caractères base64url (16 octets). */
export function isValidInvitationToken(v: unknown): v is string {
  return typeof v === "string" && /^[A-Za-z0-9_-]{22}$/.test(v);
}
