export type FratrieSibling = {
  id: string;
  nom: string;
  prenom: string;
  classe: string | null;
  status: string;
};

export function foyerFratrieSiblingsSort(list: FratrieSibling[]): FratrieSibling[] {
  return [...list].sort(
    (a, b) =>
      a.nom.localeCompare(b.nom, "fr") ||
      a.prenom.localeCompare(b.prenom, "fr") ||
      a.id.localeCompare(b.id),
  );
}

function siblingLabel(s: FratrieSibling): string {
  const nom = `${s.prenom.trim()} ${s.nom.trim().toUpperCase()}`.trim();
  const classe = s.classe?.trim();
  if (s.status === "preinscrit") {
    return classe ? `${nom} (préinscrit ${classe})` : `${nom} (préinscrit)`;
  }
  return classe ? `${nom} (${classe})` : nom;
}

/** Nombre maximal de frères et sœurs écrits dans l'agenda (familles nombreuses). */
export const FRATRIE_AGENDA_MAX = 8;

/**
 * Ligne de description Google Agenda, ex. :
 * « Fratrie chez nous : Léa DUPONT (4B), Tom DUPONT (préinscrit 6e) ».
 * Chaîne vide si aucun frère ou sœur.
 */
export function formatFratrieAgendaLine(siblings: FratrieSibling[]): string {
  if (!siblings.length) return "";
  const sorted = foyerFratrieSiblingsSort(siblings);
  const shown = sorted.slice(0, FRATRIE_AGENDA_MAX).map(siblingLabel);
  const rest = sorted.length - shown.length;
  if (rest > 0) shown.push(`et ${rest} autre${rest > 1 ? "s" : ""}`);
  return `Fratrie chez nous : ${shown.join(", ")}`;
}

export type DoublonResponsable = {
  email: string | null;
  telephone: string | null;
  userId: string | null;
  autoriteParentale: boolean;
  contactUrgence: boolean;
  peutRecuperer: boolean;
  payeur: boolean;
};

export type DoublonFoyer = {
  nbEnfants: number;
  /** Adresse concaténée (vide si aucune). */
  adresse: string;
  /** Facturation, SEPA, factures, encaissements, messagerie… */
  hasAttachedData: boolean;
  responsables: DoublonResponsable[];
};

function normEmail(v: string | null | undefined): string {
  return String(v || "").trim().toLowerCase();
}

function normPhone(v: string | null | undefined): string {
  const d = String(v || "").replace(/\D/g, "");
  // +33 6… et 06… : même numéro.
  if (d.startsWith("33") && d.length === 11) return `0${d.slice(2)}`;
  return d;
}

/**
 * Ancien foyer de l'élève = doublon de préinscription qu'on peut délier sans rien perdre :
 * un seul enfant (cet élève), aucune adresse, aucune donnée rattachée (facturation, messagerie),
 * et chaque responsable (sans compte famille) existe déjà dans le foyer cible avec le même e-mail,
 * le même téléphone (ou aucun) et au moins les mêmes coches.
 */
export function isFoyerDoublonCouvert(
  old: DoublonFoyer,
  targetResponsables: DoublonResponsable[],
): boolean {
  if (old.nbEnfants !== 1) return false;
  if (old.adresse.trim()) return false;
  if (old.hasAttachedData) return false;
  if (!old.responsables.length) return false;
  return old.responsables.every((r) => {
    if (r.userId) return false;
    const email = normEmail(r.email);
    if (!email) return false;
    const t = targetResponsables.find((x) => normEmail(x.email) === email);
    if (!t) return false;
    const phone = normPhone(r.telephone);
    if (phone && phone !== normPhone(t.telephone)) return false;
    if (r.autoriteParentale && !t.autoriteParentale) return false;
    if (r.contactUrgence && !t.contactUrgence) return false;
    if (r.peutRecuperer && !t.peutRecuperer) return false;
    if (r.payeur && !t.payeur) return false;
    return true;
  });
}
