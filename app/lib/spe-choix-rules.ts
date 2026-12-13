/**
 * Choix de spécialités — règles pures (sans base de données), partagées serveur / client.
 */

export type SpeSlot = { id: string; spe: string; startsAt: string; endsAt: string };

/** Deux plages se chevauchent si elles partagent un intervalle (bout à bout = pas de chevauchement). */
export function slotsOverlap(a: Pick<SpeSlot, "startsAt" | "endsAt">, b: Pick<SpeSlot, "startsAt" | "endsAt">): boolean {
  return new Date(a.startsAt).getTime() < new Date(b.endsAt).getTime() &&
    new Date(b.startsAt).getTime() < new Date(a.endsAt).getTime();
}

export function normalizeSpe(spe: string): string {
  return spe.trim().replace(/\s+/g, " ").toUpperCase();
}

/** Raison de refus (en français) ou null si le créneau peut être ajouté aux choix actuels. */
export function chooseBlockReason(
  current: SpeSlot[],
  target: SpeSlot,
  opts: { maxChoix: number },
): string | null {
  if (current.some((c) => c.id === target.id)) return "Ce créneau est déjà dans vos choix.";
  const spe = normalizeSpe(target.spe);
  if (current.some((c) => normalizeSpe(c.spe) === spe)) {
    return `Vous avez déjà choisi ${target.spe} : une spécialité ne peut être prise qu'une fois.`;
  }
  if (current.some((c) => slotsOverlap(c, target))) {
    return "Ce créneau chevauche un créneau déjà choisi.";
  }
  if (current.length >= opts.maxChoix) {
    return `Vous avez déjà ${opts.maxChoix} choix : retirez-en un pour en changer.`;
  }
  return null;
}

/** Une sélection est validable si elle respecte min/max, sans spé en double ni chevauchement. */
export function validateSelection(
  slots: SpeSlot[],
  opts: { minChoix: number; maxChoix: number },
): { ok: true } | { ok: false; reason: string } {
  if (slots.length < opts.minChoix) {
    const manque = opts.minChoix - slots.length;
    return { ok: false, reason: `Il manque ${manque} choix (minimum ${opts.minChoix}).` };
  }
  if (slots.length > opts.maxChoix) return { ok: false, reason: `Maximum ${opts.maxChoix} choix.` };
  const seen = new Set<string>();
  for (const s of slots) {
    const k = normalizeSpe(s.spe);
    if (seen.has(k)) return { ok: false, reason: "Une spécialité apparaît deux fois." };
    seen.add(k);
  }
  for (let i = 0; i < slots.length; i++) {
    for (let j = i + 1; j < slots.length; j++) {
      if (slotsOverlap(slots[i], slots[j])) return { ok: false, reason: "Deux créneaux se chevauchent." };
    }
  }
  return { ok: true };
}

/** « 9h30-10h30 », « 9h30 - 12h30 », « 9:30–10:30 » → minutes depuis minuit, ou null. */
export function parseHoraire(raw: string): { start: number; end: number } | null {
  const m = String(raw || "")
    .toLowerCase()
    .replace(/\s+/g, "")
    .match(/^(\d{1,2})(?:h|:)(\d{0,2})[-–—à]+(\d{1,2})(?:h|:)(\d{0,2})$/);
  if (!m) return null;
  const start = Number(m[1]) * 60 + Number(m[2] || 0);
  const end = Number(m[3]) * 60 + Number(m[4] || 0);
  if (!(start >= 0 && end > start && end <= 24 * 60)) return null;
  return { start, end };
}

/** Découpe une plage en créneaux de `dureeMin` ; le reste trop court est ignoré. */
export function splitRange(start: number, end: number, dureeMin: number): Array<{ start: number; end: number }> {
  const d = Math.max(5, Math.floor(dureeMin));
  const out: Array<{ start: number; end: number }> = [];
  for (let t = start; t + d <= end; t += d) out.push({ start: t, end: t + d });
  return out;
}

/** Durée de groupe pour une spé : surcharge par spé (ex. STSS = 60) sinon durée par défaut. */
export function dureeForSpe(spe: string, defaut: number, overrides: Record<string, number>): number {
  const k = normalizeSpe(spe);
  for (const [key, v] of Object.entries(overrides)) {
    if (normalizeSpe(key) === k && Number.isFinite(v) && v >= 5) return v;
  }
  return defaut;
}
