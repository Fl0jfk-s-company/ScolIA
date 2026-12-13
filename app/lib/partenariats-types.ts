/**
 * Types & helpers — Partenariats & offres.
 */

export const PARTENARIAT_KINDS = ["info", "inscription"] as const;
export type PartenariatKind = (typeof PARTENARIAT_KINDS)[number];

export const PARTENARIAT_CYCLES = ["ecole", "college", "lycee"] as const;
export type PartenariatCycle = (typeof PARTENARIAT_CYCLES)[number];

export const PARTENARIAT_CYCLE_LABELS: Record<PartenariatCycle, string> = {
  ecole: "École",
  college: "Collège",
  lycee: "Lycée",
};

/** Niveaux « métier » (pas les divisions 3A/3B). */
export const PARTENARIAT_NIVEAUX_BY_CYCLE: Record<PartenariatCycle, { id: string; label: string }[]> =
  {
    ecole: [
      { id: "tps", label: "TPS" },
      { id: "ps", label: "PS" },
      { id: "ms", label: "MS" },
      { id: "gs", label: "GS" },
      { id: "cp", label: "CP" },
      { id: "ce1", label: "CE1" },
      { id: "ce2", label: "CE2" },
      { id: "cm1", label: "CM1" },
      { id: "cm2", label: "CM2" },
    ],
    college: [
      { id: "6eme", label: "6ᵉ" },
      { id: "5eme", label: "5ᵉ" },
      { id: "4eme", label: "4ᵉ" },
      { id: "3eme", label: "3ᵉ" },
    ],
    lycee: [
      { id: "2nde", label: "2ⁿᵈᵉ" },
      { id: "1ere", label: "1ʳᵉ" },
      { id: "terminale", label: "Terminale" },
    ],
  };

export const PARTENARIAT_ALL_NIVEAUX = PARTENARIAT_CYCLES.flatMap(
  (c) => PARTENARIAT_NIVEAUX_BY_CYCLE[c],
);

export const PARTENARIAT_INSCRIPTION_STATUSES = [
  "soumise",
  "validee",
  "refusee",
  "annulee",
] as const;
export type PartenariatInscriptionStatus = (typeof PARTENARIAT_INSCRIPTION_STATUSES)[number];

export const PARTENARIAT_INSCRIPTION_STATUS_LABELS: Record<PartenariatInscriptionStatus, string> = {
  soumise: "Soumise",
  validee: "Validée",
  refusee: "Refusée",
  annulee: "Annulée",
};

/** CSV pour Excel : BOM (accents) et neutralisation des formules saisies. */
export function partenariatCsv(rows: string[][]): string {
  const cell = (v: string) => {
    // Un numéro « +33 6 … » reste tel quel : il ne peut rien exécuter.
    const risky = /^[=+\-@\t\r]/.test(v) && !/^\+[\d ().-]+$/.test(v);
    return `"${(risky ? `'${v}` : v).replace(/"/g, '""')}"`;
  };
  return "﻿" + rows.map((r) => r.map(cell).join(";")).join("\r\n");
}

export type PartenariatCtaLink = {
  label: string;
  url: string;
};

export type PartenariatTarif = {
  label: string;
  amountCents?: number | null;
  amountLabel?: string;
  note?: string;
};

/* ─── Formulaire d’inscription paramétrable ─── */

/** En-tête portant la session famille (après code reçu par e-mail). */
export const PARTENARIAT_SESSION_HEADER = "x-partenariat-session";

export const PARTENARIAT_QUESTION_TYPES = ["texte", "oui_non", "choix"] as const;
export type PartenariatQuestionType = (typeof PARTENARIAT_QUESTION_TYPES)[number];
export const PARTENARIAT_QUESTION_TYPE_LABELS: Record<PartenariatQuestionType, string> = {
  texte: "Réponse libre",
  oui_non: "Oui / Non",
  choix: "Choix dans une liste",
};

export type PartenariatFormQuestion = {
  id: string;
  label: string;
  help: string;
  type: PartenariatQuestionType;
  choices: string[];
  required: boolean;
};

export type PartenariatFormDocument = {
  id: string;
  label: string;
  help: string;
  required: boolean;
};

/** Pièce déposée, vue côté écrans (la clé S3 reste côté serveur). */
export type PartenariatInscriptionDocumentView = {
  docId: string;
  label: string;
  fileName: string;
  size: number;
};

/** Documents acceptés : PDF et photos. */
export const PARTENARIAT_DOC_MAX_BYTES = 10 * 1024 * 1024;
export const PARTENARIAT_DOC_TYPES: Record<string, string> = {
  "application/pdf": "pdf",
  "image/jpeg": "jpg",
  "image/png": "png",
  "image/heic": "heic",
  "image/webp": "webp",
};

function cleanId(v: unknown, fallback: string): string {
  const s = typeof v === "string" ? v.trim() : "";
  return /^[a-z0-9_-]{1,40}$/i.test(s) ? s : fallback;
}

export function sanitizeFormQuestions(input: unknown): PartenariatFormQuestion[] {
  if (!Array.isArray(input)) return [];
  const out: PartenariatFormQuestion[] = [];
  const seen = new Set<string>();
  input.slice(0, 30).forEach((raw, i) => {
    if (!raw || typeof raw !== "object") return;
    const r = raw as Record<string, unknown>;
    const label = String(r.label ?? "").trim().slice(0, 300);
    if (!label) return;
    let id = cleanId(r.id, `q${i + 1}`);
    while (seen.has(id)) id = `${id}_${i}`;
    seen.add(id);
    const type = (PARTENARIAT_QUESTION_TYPES as readonly string[]).includes(String(r.type))
      ? (String(r.type) as PartenariatQuestionType)
      : "texte";
    const choices = Array.isArray(r.choices)
      ? r.choices.map((c) => String(c ?? "").trim().slice(0, 120)).filter(Boolean).slice(0, 20)
      : [];
    out.push({
      id,
      label,
      help: String(r.help ?? "").trim().slice(0, 500),
      type: type === "choix" && choices.length === 0 ? "texte" : type,
      choices: type === "choix" ? choices : [],
      required: r.required === true,
    });
  });
  return out;
}

export function sanitizeFormDocuments(input: unknown): PartenariatFormDocument[] {
  if (!Array.isArray(input)) return [];
  const out: PartenariatFormDocument[] = [];
  const seen = new Set<string>();
  input.slice(0, 15).forEach((raw, i) => {
    if (!raw || typeof raw !== "object") return;
    const r = raw as Record<string, unknown>;
    const label = String(r.label ?? "").trim().slice(0, 200);
    if (!label) return;
    let id = cleanId(r.id, `d${i + 1}`);
    while (seen.has(id)) id = `${id}_${i}`;
    seen.add(id);
    out.push({
      id,
      label,
      help: String(r.help ?? "").trim().slice(0, 500),
      required: r.required === true,
    });
  });
  return out;
}

/** Réponse obligatoire manquante ou invalide → message ; sinon null. */
export function validateAnswers(
  questions: PartenariatFormQuestion[],
  answers: Record<string, string>,
): string | null {
  for (const q of questions) {
    const v = (answers[q.id] ?? "").trim();
    if (!v) {
      if (q.required) return `Réponse manquante : « ${q.label} ».`;
      continue;
    }
    if (q.type === "oui_non" && v !== "oui" && v !== "non") return `Réponse invalide : « ${q.label} ».`;
    if (q.type === "choix" && !q.choices.includes(v)) return `Réponse invalide : « ${q.label} ».`;
  }
  return null;
}

/** Code niveau de l’offre (« 3eme », « 2nde »…) à partir du libellé calculé depuis la classe. */
export function niveauCodeFromLabel(label: string | null | undefined): string | null {
  const map: Record<string, string> = {
    PS: "ps", MS: "ms", GS: "gs", CP: "cp", CE1: "ce1", CE2: "ce2", CM1: "cm1", CM2: "cm2",
    "6e": "6eme", "5e": "5eme", "4e": "4eme", "3e": "3eme",
    "2nde": "2nde", "1re": "1ere", Tle: "terminale",
  };
  return label ? map[label] ?? null : null;
}

export type PartenariatOffreRecord = {
  id: string;
  etablissementId: string;
  slug: string;
  title: string;
  shortDescription: string;
  body: string;
  logoS3Key: string | null;
  logoUrl: string | null;
  kind: PartenariatKind;
  cycles: PartenariatCycle[];
  niveaux: string[];
  categoryLabel: string;
  contactName: string;
  contactRole: string;
  contactEmail: string;
  contactPhone: string;
  partnerContactName: string;
  partnerContactRole: string;
  partnerContactEmail: string;
  partnerContactPhone: string;
  ctaLinks: PartenariatCtaLink[];
  tarifs: PartenariatTarif[];
  demarche: string;
  formQuestions: PartenariatFormQuestion[];
  formDocuments: PartenariatFormDocument[];
  engagementText: string;
  requireSignature: boolean;
  notifyEmail: string | null;
  maxPlaces: number | null;
  inscriptionOpensAt: string | null;
  inscriptionClosesAt: string | null;
  enabled: boolean;
  sortOrder: number;
  creneauxEnabled: boolean;
  creneauxLabel: string;
  creneauxChangeDeadlineHours: number;
  partnerLabel: string;
  /** Un lien partenaire est actif (le secret n’est jamais renvoyé). */
  partnerLinkActive: boolean;
  partnerLinkCreatedAt: string | null;
  currentEtapeId: string | null;
  publishedAt: string | null;
  createdAt: string;
  updatedAt: string;
  /** Rempli côté listes admin / public. */
  evenementsCount?: number;
  inscriptionsCount?: number;
  placesRemaining?: number | null;
};

export type PartenariatEvenementRecord = {
  id: string;
  etablissementId: string;
  offreId: string;
  title: string;
  startsAt: string;
  endsAt: string | null;
  location: string;
  notes: string;
  createdAt: string;
  updatedAt: string;
};

export type PartenariatInscriptionRecord = {
  id: string;
  etablissementId: string;
  offreId: string;
  eleveFirstName: string;
  eleveLastName: string;
  eleveNiveau: string;
  eleveClasse: string;
  eleveBirthDate: string | null;
  parentFirstName: string;
  parentLastName: string;
  parentEmail: string;
  parentPhone: string;
  engagementAcceptedAt: string;
  signatureS3Key: string | null;
  /** Élève de l’établissement (null pour les anciennes inscriptions saisies à la main). */
  eleveId: string | null;
  answers: Record<string, string>;
  documents: PartenariatInscriptionDocumentView[];
  emailVerifiedAt: string | null;
  status: PartenariatInscriptionStatus;
  adminNote: string;
  paymentStatus: PartenariatPaymentStatus;
  refundStatus: PartenariatRefundStatus;
  refundLabel: string;
  creneauId: string | null;
  creneauSetBy: PartenariatCreneauActor | null;
  creneauSetAt: string | null;
  createdAt: string;
  updatedAt: string;
};

/* ─── Parcours : paiement, calendrier commun, créneaux ─── */

export const PARTENARIAT_PAYMENT_STATUSES = ["en_attente", "regle", "exonere"] as const;
export type PartenariatPaymentStatus = (typeof PARTENARIAT_PAYMENT_STATUSES)[number];
export const PARTENARIAT_PAYMENT_LABELS: Record<PartenariatPaymentStatus, string> = {
  en_attente: "En attente",
  regle: "Réglé",
  exonere: "Rien à régler",
};

export const PARTENARIAT_REFUND_STATUSES = ["", "a_verser", "verse"] as const;
export type PartenariatRefundStatus = (typeof PARTENARIAT_REFUND_STATUSES)[number];
export const PARTENARIAT_REFUND_LABELS: Record<PartenariatRefundStatus, string> = {
  "": "Aucun",
  a_verser: "À verser",
  verse: "Versé",
};

export type PartenariatCreneauActor = "famille" | "partenaire" | "etablissement";

export function isPaymentStatus(v: unknown): v is PartenariatPaymentStatus {
  return typeof v === "string" && (PARTENARIAT_PAYMENT_STATUSES as readonly string[]).includes(v);
}
export function isRefundStatus(v: unknown): v is PartenariatRefundStatus {
  return typeof v === "string" && (PARTENARIAT_REFUND_STATUSES as readonly string[]).includes(v);
}

/** Délai affiché aux familles (« 7 jours », « 48 heures »). */
export function formatDeadline(hours: number): string {
  if (hours > 0 && hours % 24 === 0) {
    const d = hours / 24;
    return `${d} jour${d > 1 ? "s" : ""}`;
  }
  return `${hours} heure${hours > 1 ? "s" : ""}`;
}

export type PartenariatEtapeRecord = {
  id: string;
  offreId: string;
  title: string;
  periodLabel: string;
  description: string;
  sortOrder: number;
};

export type PartenariatEtapeState = "passee" | "en_cours" | "a_venir";

/** Créneau vu par l’établissement (avec les élèves placés). */
export type PartenariatCreneauRecord = {
  id: string;
  offreId: string;
  startsAt: string;
  endsAt: string | null;
  places: number;
  location: string;
  notes: string;
  status: "ouvert" | "annule";
  cancelReason: string;
  createdBy: "partenaire" | "etablissement";
  eleves: Array<{ inscriptionId: string; name: string; classe: string }>;
};

/** Espace partenaire (lien secret) : uniquement nom et classe des élèves placés. */
export type PartenariatPartnerSpace = {
  schoolName: string;
  offreTitle: string;
  partnerLabel: string;
  creneauxLabel: string;
  /** Élèves validés encore sans créneau (nombre seulement). */
  elevesSansCreneau: number;
  creneaux: PartenariatCreneauRecord[];
};

/** Dossier d’une famille (lien personnel). */
export type PartenariatFamilyDossier = {
  schoolName: string;
  offre: {
    title: string;
    slug: string;
    logoUrl: string | null;
    shortDescription: string;
    contactName: string;
    contactRole: string;
    contactEmail: string;
    contactPhone: string;
    tarifs: PartenariatTarif[];
    creneauxEnabled: boolean;
    creneauxLabel: string;
    creneauxChangeDeadlineHours: number;
  };
  inscription: {
    eleveFirstName: string;
    eleveLastName: string;
    eleveNiveau: string;
    eleveClasse: string;
    status: PartenariatInscriptionStatus;
    paymentStatus: PartenariatPaymentStatus;
    refundStatus: PartenariatRefundStatus;
    refundLabel: string;
    createdAt: string;
  };
  evenements: Array<{ id: string; title: string; startsAt: string; endsAt: string | null; location: string; notes: string }>;
  etapes: Array<{ id: string; title: string; periodLabel: string; description: string; state: PartenariatEtapeState }>;
  /** Créneau actuel de l’élève. */
  creneau: {
    id: string;
    startsAt: string;
    endsAt: string | null;
    location: string;
    notes: string;
    /** La famille peut encore le changer ou le libérer. */
    canChange: boolean;
  } | null;
  /** La famille peut choisir un créneau (inscription validée, créneaux ouverts). */
  canChooseCreneau: boolean;
  /** Créneaux encore choisissables (futurs, ouverts, avec place, hors délai). */
  creneauxDisponibles: Array<{
    id: string;
    startsAt: string;
    endsAt: string | null;
    location: string;
    notes: string;
    placesRemaining: number;
  }>;
};

/** Payload catalogue public (sans emails internes sensibles hors contacts affichés). */
export type PartenariatOffrePublicCard = {
  slug: string;
  title: string;
  shortDescription: string;
  logoUrl: string | null;
  kind: PartenariatKind;
  cycles: PartenariatCycle[];
  niveaux: string[];
  categoryLabel: string;
};

export type PartenariatOffrePublicDetail = PartenariatOffrePublicCard & {
  body: string;
  contactName: string;
  contactRole: string;
  contactEmail: string;
  contactPhone: string;
  partnerContactName: string;
  partnerContactRole: string;
  partnerContactEmail: string;
  partnerContactPhone: string;
  ctaLinks: PartenariatCtaLink[];
  tarifs: PartenariatTarif[];
  demarche: string;
  formQuestions: PartenariatFormQuestion[];
  formDocuments: PartenariatFormDocument[];
  engagementText: string;
  requireSignature: boolean;
  maxPlaces: number | null;
  placesRemaining: number | null;
  inscriptionOpen: boolean;
  inscriptionOpensAt: string | null;
  inscriptionClosesAt: string | null;
  schoolName: string;
  evenements: Array<{
    id: string;
    title: string;
    startsAt: string;
    endsAt: string | null;
    location: string;
    notes: string;
  }>;
};

export const DEFAULT_ENGAGEMENT_TEXT =
  "Je m’engage à régler les sommes dues liées à cette inscription selon les modalités communiquées par l’établissement.";

export function isPartenariatKind(v: unknown): v is PartenariatKind {
  return typeof v === "string" && (PARTENARIAT_KINDS as readonly string[]).includes(v);
}

export function isPartenariatCycle(v: unknown): v is PartenariatCycle {
  return typeof v === "string" && (PARTENARIAT_CYCLES as readonly string[]).includes(v);
}

export function isPartenariatInscriptionStatus(v: unknown): v is PartenariatInscriptionStatus {
  return (
    typeof v === "string" &&
    (PARTENARIAT_INSCRIPTION_STATUSES as readonly string[]).includes(v)
  );
}

export function sanitizeCycles(input: unknown): PartenariatCycle[] {
  if (!Array.isArray(input)) return [];
  const out: PartenariatCycle[] = [];
  for (const c of input) {
    if (isPartenariatCycle(c) && !out.includes(c)) out.push(c);
  }
  return PARTENARIAT_CYCLES.filter((c) => out.includes(c));
}

export function sanitizeNiveaux(input: unknown): string[] {
  if (!Array.isArray(input)) return [];
  const allowed = new Set(PARTENARIAT_ALL_NIVEAUX.map((n) => n.id));
  const out: string[] = [];
  for (const raw of input) {
    const id = String(raw || "")
      .trim()
      .toLowerCase();
    if (id && allowed.has(id) && !out.includes(id)) out.push(id);
  }
  return out;
}

export function sanitizeCtaLinks(input: unknown): PartenariatCtaLink[] {
  if (!Array.isArray(input)) return [];
  const out: PartenariatCtaLink[] = [];
  for (const row of input) {
    if (!row || typeof row !== "object") continue;
    const label = String((row as { label?: unknown }).label || "").trim().slice(0, 120);
    const url = String((row as { url?: unknown }).url || "").trim().slice(0, 2000);
    if (!label || !url) continue;
    out.push({ label, url });
  }
  return out.slice(0, 20);
}

export function sanitizeTarifs(input: unknown): PartenariatTarif[] {
  if (!Array.isArray(input)) return [];
  const out: PartenariatTarif[] = [];
  for (const row of input) {
    if (!row || typeof row !== "object") continue;
    const label = String((row as { label?: unknown }).label || "").trim().slice(0, 200);
    if (!label) continue;
    const amountLabel = String((row as { amountLabel?: unknown }).amountLabel || "")
      .trim()
      .slice(0, 80);
    const note = String((row as { note?: unknown }).note || "").trim().slice(0, 500);
    const centsRaw = (row as { amountCents?: unknown }).amountCents;
    let amountCents: number | null = null;
    if (typeof centsRaw === "number" && Number.isFinite(centsRaw)) {
      amountCents = Math.round(centsRaw);
    } else if (typeof centsRaw === "string" && centsRaw.trim()) {
      const n = Number(centsRaw);
      if (Number.isFinite(n)) amountCents = Math.round(n);
    }
    out.push({
      label,
      amountCents,
      amountLabel: amountLabel || undefined,
      note: note || undefined,
    });
  }
  return out.slice(0, 30);
}

/**
 * Valeur d'un champ `datetime-local` (heure locale du navigateur) à partir d'un
 * instant ISO. Découper l'ISO (UTC) décalait l'heure à chaque enregistrement.
 */
export function isoToDateTimeLocal(iso: string | null | undefined): string {
  if (!iso) return "";
  const d = new Date(iso);
  if (!Number.isFinite(d.getTime())) return "";
  const p = (n: number) => String(n).padStart(2, "0");
  return `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())}T${p(d.getHours())}:${p(d.getMinutes())}`;
}

/** Segments d\u2019URL r\u00e9serv\u00e9s aux espaces famille et partenaire. */
const RESERVED_SLUGS = new Set(["dossier", "partenaire"]);

export function slugifyPartenariat(input: string): string {
  const slug =
    input
      .normalize("NFD")
      .replace(/[\u0300-\u036f]/g, "")
      .toLowerCase()
      .replace(/[^a-z0-9]+/g, "-")
      .replace(/^-+|-+$/g, "")
      .slice(0, 80) || "offre";
  return RESERVED_SLUGS.has(slug) ? `${slug}-offre` : slug;
}

export function niveauLabel(id: string): string {
  const hit = PARTENARIAT_ALL_NIVEAUX.find((n) => n.id === id);
  return hit?.label || id;
}

export function cycleLabels(cycles: PartenariatCycle[]): string {
  return cycles.map((c) => PARTENARIAT_CYCLE_LABELS[c]).join(" · ");
}

/** Offre visible pour un filtre cycle (+ niveau optionnel). */
export function offreMatchesFilters(
  offre: { cycles: PartenariatCycle[]; niveaux: string[] },
  cycle: PartenariatCycle | null,
  niveau: string | null,
): boolean {
  if (cycle) {
    if (offre.cycles.length > 0 && !offre.cycles.includes(cycle)) return false;
  }
  if (niveau) {
    if (offre.niveaux.length > 0 && !offre.niveaux.includes(niveau)) return false;
  }
  return true;
}

export function isInscriptionWindowOpen(offre: {
  kind: PartenariatKind;
  enabled: boolean;
  inscriptionOpensAt: string | null;
  inscriptionClosesAt: string | null;
  placesRemaining?: number | null;
}): boolean {
  if (offre.kind !== "inscription" || !offre.enabled) return false;
  const now = Date.now();
  if (offre.inscriptionOpensAt) {
    const t = Date.parse(offre.inscriptionOpensAt);
    if (Number.isFinite(t) && now < t) return false;
  }
  if (offre.inscriptionClosesAt) {
    const t = Date.parse(offre.inscriptionClosesAt);
    if (Number.isFinite(t) && now > t) return false;
  }
  if (typeof offre.placesRemaining === "number" && offre.placesRemaining <= 0) return false;
  return true;
}

export function formatTarifLine(t: PartenariatTarif): string {
  if (t.amountLabel?.trim()) return `${t.label} — ${t.amountLabel.trim()}`;
  if (typeof t.amountCents === "number") {
    const euros = (t.amountCents / 100).toLocaleString("fr-FR", {
      style: "currency",
      currency: "EUR",
    });
    return `${t.label} — ${euros}`;
  }
  return t.label;
}

/** Adresses de notification d’une offre : stockées dans un seul champ, séparées par des virgules. */
export function parseNotifyEmails(raw: string | null | undefined): string[] {
  const seen = new Set<string>();
  const out: string[] = [];
  for (const part of String(raw || "").split(/[,;\s]+/)) {
    const email = part.trim();
    const key = email.toLowerCase();
    if (!email || seen.has(key) || !/^[^@\s]+@[^@\s]+\.[^@\s]+$/.test(email)) continue;
    seen.add(key);
    out.push(email.slice(0, 200));
  }
  return out.slice(0, 20);
}

export function joinNotifyEmails(emails: string[]): string | null {
  const list = parseNotifyEmails(emails.join(","));
  return list.length ? list.join(", ") : null;
}
