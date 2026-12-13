import "server-only";

/**
 * Remplacements de surveillants — accès base de données.
 * Gestionnaire désignée dans les réglages (aucun rôle en dur). Destinataires : lien personnel (jeton),
 * sans compte requis. Seule l'empreinte du secret est stockée ; le jeton en clair n'est renvoyé qu'une fois.
 */
import { createHash, randomBytes } from "node:crypto";
import { and, asc, desc, eq, gte, inArray, isNotNull, isNull, or, sql } from "drizzle-orm";
import { getDb, isDatabaseConfigured } from "@/db/index";
import {
  remplacementAttribution,
  remplacementCreneau,
  remplacementDemande,
  remplacementDestinataire,
  remplacementInvitation,
  remplacementReglages,
  remplacementReponse,
  smsEnvoi,
  user,
} from "@/db/schema";
import { maskPhone, normalizeFrenchMobile } from "@/app/lib/sms/gsm";
import { requireEtabId } from "@/app/lib/partenariats-db";
import {
  blocageDecision,
  blocageReponse,
  computeInvitationExpiry,
  demandeComplete,
  couvertureCreneau,
  invitationValide,
  isValidDateIso,
  isValidInvitationToken,
  statutDerive,
  validateCreneaux,
  type CouvertureCreneau,
  type CreneauInput,
  type DemandeStatut,
} from "@/app/lib/remplacements-rules";

/* ─────────────── Erreurs publiques ─────────────── */

/** Erreur dont le message (français) peut être montré à l'utilisateur. */
export class RemplacementError extends Error {
  constructor(message: string) {
    super(message);
    this.name = "RemplacementError";
  }
}

const GENERIC_ERROR = "Une erreur est survenue. Réessayez dans un instant.";

/** Message affichable : celui des RemplacementError, sinon un message générique (rien de technique). */
export function publicRemplacementError(e: unknown): string {
  return e instanceof RemplacementError ? e.message : GENERIC_ERROR;
}

function ensureDb() {
  if (!isDatabaseConfigured()) throw new Error("Base de données non configurée.");
  return getDb();
}

const iso = (d: Date | null | undefined) => (d ? d.toISOString() : null);

function hashSecret(secret: string): string {
  return createHash("sha256").update(`remplacement-invitation:${secret}`, "utf8").digest("hex");
}

/** Jeton court : 16 octets aléatoires (128 bits) en base64url = 22 caractères. */
function generateToken(): string {
  return randomBytes(16).toString("base64url");
}

/* ─────────────── Réglages ─────────────── */

export type RemplacementReglages = {
  gestionnaireUserId: string | null;
  smsExpediteur: string;
  smsActif: boolean;
  smsModeEssai: boolean;
  updatedAt: string | null;
};

const DEFAULT_REGLAGES: RemplacementReglages = {
  gestionnaireUserId: null,
  smsExpediteur: "",
  smsActif: false,
  smsModeEssai: true,
  updatedAt: null,
};

export async function getReglages(etablissementId?: string): Promise<RemplacementReglages> {
  if (!isDatabaseConfigured()) return { ...DEFAULT_REGLAGES };
  const etabId = await requireEtabId(etablissementId);
  const [r] = await getDb()
    .select()
    .from(remplacementReglages)
    .where(eq(remplacementReglages.etablissementId, etabId))
    .limit(1);
  if (!r) return { ...DEFAULT_REGLAGES };
  return {
    gestionnaireUserId: r.gestionnaireUserId,
    smsExpediteur: r.smsExpediteur,
    smsActif: r.smsActif,
    smsModeEssai: r.smsModeEssai,
    updatedAt: iso(r.updatedAt),
  };
}

export type ReglagesInput = {
  gestionnaireUserId?: string | null;
  smsExpediteur?: string;
  smsActif?: boolean;
  smsModeEssai?: boolean;
};

/** Expéditeur SMS : 3 à 11 caractères alphanumériques (norme des expéditeurs alphanumériques). */
function cleanExpediteur(raw: string): string {
  const v = raw.trim();
  if (!v) return "";
  if (!/^[A-Za-z0-9]{3,11}$/.test(v) || /^\d+$/.test(v)) {
    throw new RemplacementError("Expéditeur SMS invalide : 3 à 11 lettres ou chiffres, sans espace.");
  }
  return v;
}

export async function upsertReglages(input: ReglagesInput, acteur: string): Promise<RemplacementReglages> {
  const etabId = await requireEtabId();
  const cur = await getReglages(etabId);
  const gest = input.gestionnaireUserId?.trim();
  if (gest) {
    const [u] = await ensureDb()
      .select({ id: user.id })
      .from(user)
      .where(and(eq(user.etablissementId, etabId), or(eq(user.externalUserId, gest), eq(user.id, gest))))
      .limit(1);
    if (!u) throw new RemplacementError("Cette personne n'a pas de compte dans cet établissement.");
  }
  const next = {
    gestionnaireUserId:
      input.gestionnaireUserId === undefined ? cur.gestionnaireUserId : input.gestionnaireUserId?.trim() || null,
    smsExpediteur: input.smsExpediteur === undefined ? cur.smsExpediteur : cleanExpediteur(input.smsExpediteur),
    smsActif: input.smsActif ?? cur.smsActif,
    smsModeEssai: input.smsModeEssai ?? cur.smsModeEssai,
  };
  const now = new Date();
  await ensureDb()
    .insert(remplacementReglages)
    .values({ etablissementId: etabId, ...next, updatedAt: now, updatedBy: acteur })
    .onConflictDoUpdate({
      target: remplacementReglages.etablissementId,
      set: { ...next, updatedAt: now, updatedBy: acteur },
    });
  return { ...next, updatedAt: now.toISOString() };
}

/** Vrai si l'utilisateur (identifiant externe) est la gestionnaire désignée de l'établissement courant. */
export async function isRemplacementsGestionnaire(userExternalId: string | null | undefined): Promise<boolean> {
  const id = String(userExternalId || "").trim();
  if (!id || !isDatabaseConfigured()) return false;
  const r = await getReglages();
  return Boolean(r.gestionnaireUserId) && r.gestionnaireUserId === id;
}

/* ─────────────── Destinataires ─────────────── */

export type RemplacementDestinataireRecord = {
  id: string;
  userId: string;
  displayName: string;
  email: string;
  phoneMobile: string | null;
  actif: boolean;
};

type DestRow = typeof remplacementDestinataire.$inferSelect;

function mapDest(r: DestRow): RemplacementDestinataireRecord {
  return {
    id: r.id,
    userId: r.userId,
    displayName: r.displayName,
    email: r.email,
    phoneMobile: r.phoneMobile,
    actif: r.actif,
  };
}

export async function listDestinataires(opts: { includeInactifs?: boolean } = {}): Promise<RemplacementDestinataireRecord[]> {
  const etabId = await requireEtabId();
  const conds = [eq(remplacementDestinataire.etablissementId, etabId)];
  if (!opts.includeInactifs) conds.push(eq(remplacementDestinataire.actif, true));
  const rows = await ensureDb()
    .select()
    .from(remplacementDestinataire)
    .where(and(...conds))
    .orderBy(asc(remplacementDestinataire.displayName));
  return rows.map(mapDest);
}

export type DestinataireInput = {
  userId: string;
  displayName: string;
  email?: string;
  phoneMobile?: string | null;
  actif?: boolean;
};

export async function upsertDestinataire(input: DestinataireInput): Promise<RemplacementDestinataireRecord> {
  const etabId = await requireEtabId();
  const userId = String(input.userId || "").trim().slice(0, 200);
  const displayName = String(input.displayName || "").trim().slice(0, 200);
  if (!userId || !displayName) throw new RemplacementError("Personne invalide.");
  const email = String(input.email || "").trim().toLowerCase().slice(0, 320);
  if (email && !/^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(email)) throw new RemplacementError("Adresse e-mail invalide.");
  let phone: string | null = null;
  if (input.phoneMobile && input.phoneMobile.trim()) {
    phone = normalizeFrenchMobile(input.phoneMobile);
    if (!phone) throw new RemplacementError("Numéro invalide : un portable (06 ou 07) est nécessaire pour recevoir des SMS.");
  }
  const actif = input.actif ?? true;
  const [row] = await ensureDb()
    .insert(remplacementDestinataire)
    .values({ etablissementId: etabId, userId, displayName, email, phoneMobile: phone, actif })
    .onConflictDoUpdate({
      target: [remplacementDestinataire.etablissementId, remplacementDestinataire.userId],
      set: { displayName, email, phoneMobile: phone, actif },
    })
    .returning();
  return mapDest(row);
}

export async function desactiverDestinataire(id: string): Promise<void> {
  const etabId = await requireEtabId();
  await ensureDb()
    .update(remplacementDestinataire)
    .set({ actif: false })
    .where(and(eq(remplacementDestinataire.id, id), eq(remplacementDestinataire.etablissementId, etabId)));
}

/* ─────────────── Demandes ─────────────── */

type DemandeRow = typeof remplacementDemande.$inferSelect;
type CreneauRow = typeof remplacementCreneau.$inferSelect;

export type DemandeInput = {
  date: string;
  remplaceLabel?: string;
  remplaceUserId?: string | null;
  note?: string;
  deadline?: string | null;
  creneaux: CreneauInput[];
};

export type RemplacementCreneauRecord = {
  id: string;
  debut: string;
  fin: string;
  mission: string;
  lieu: string;
  ordre: number;
};

export type RemplacementDemandeSummary = {
  id: string;
  date: string;
  remplaceLabel: string;
  note: string;
  statut: DemandeStatut;
  deadline: string | null;
  createdAt: string;
  decidedAt: string | null;
  nbCreneaux: number;
  nbInvitations: number;
  nbReponses: number;
};

function mapCreneau(c: CreneauRow): RemplacementCreneauRecord {
  return { id: c.id, debut: c.debut, fin: c.fin, mission: c.mission, lieu: c.lieu, ordre: c.ordre };
}

function derivedStatut(d: DemandeRow, now = new Date()): DemandeStatut {
  return statutDerive({ statut: d.statut, date: d.date, deadline: d.deadline, decidedAt: d.decidedAt }, now);
}

async function loadDemande(etabId: string, id: string): Promise<DemandeRow> {
  const [row] = await ensureDb()
    .select()
    .from(remplacementDemande)
    .where(and(eq(remplacementDemande.id, id), eq(remplacementDemande.etablissementId, etabId)))
    .limit(1);
  if (!row) throw new RemplacementError("Demande introuvable.");
  return row;
}

export async function createDemande(input: DemandeInput, acteur: string): Promise<{ id: string }> {
  const etabId = await requireEtabId();
  if (!isValidDateIso(input.date)) throw new RemplacementError("Date invalide.");
  const err = validateCreneaux(input.creneaux);
  if (err) throw new RemplacementError(err);
  let deadline: Date | null = null;
  if (input.deadline) {
    deadline = new Date(input.deadline);
    if (Number.isNaN(deadline.getTime())) throw new RemplacementError("Heure limite invalide.");
    if (deadline.getTime() <= Date.now()) throw new RemplacementError("L'heure limite est déjà passée.");
  }
  const remplaceUserId = input.remplaceUserId?.trim() || null;
  const remplaceLabel = String(input.remplaceLabel || "").trim().slice(0, 200);
  if (!remplaceLabel && !remplaceUserId) throw new RemplacementError("Indiquez la personne à remplacer.");

  return ensureDb().transaction(async (tx) => {
    const [d] = await tx
      .insert(remplacementDemande)
      .values({
        etablissementId: etabId,
        date: input.date,
        remplaceLabel,
        remplaceUserId,
        note: String(input.note || "").trim().slice(0, 2000),
        deadline,
        createdBy: acteur,
      })
      .returning({ id: remplacementDemande.id });
    await tx.insert(remplacementCreneau).values(
      input.creneaux.map((c, i) => ({
        demandeId: d.id,
        etablissementId: etabId,
        debut: c.debut,
        fin: c.fin,
        mission: String(c.mission || "").trim().slice(0, 300),
        lieu: String(c.lieu || "").trim().slice(0, 200),
        ordre: i,
      })),
    );
    return { id: d.id };
  });
}

/** Liste des demandes (les plus récentes d'abord) ; `depuis` (AAAA-MM-JJ) filtre sur la date de la demande. */
export async function listDemandes(opts: { depuis?: string; statut?: DemandeStatut } = {}): Promise<RemplacementDemandeSummary[]> {
  const etabId = await requireEtabId();
  const db = ensureDb();
  const conds = [eq(remplacementDemande.etablissementId, etabId)];
  if (opts.depuis && isValidDateIso(opts.depuis)) conds.push(gte(remplacementDemande.date, opts.depuis));
  const rows = await db
    .select()
    .from(remplacementDemande)
    .where(and(...conds))
    .orderBy(desc(remplacementDemande.date), desc(remplacementDemande.createdAt))
    .limit(300);
  if (!rows.length) return [];
  const ids = rows.map((r) => r.id);
  const [cren, invs] = await Promise.all([
    db
      .select({ demandeId: remplacementCreneau.demandeId, n: sql<number>`count(*)::int` })
      .from(remplacementCreneau)
      .where(inArray(remplacementCreneau.demandeId, ids))
      .groupBy(remplacementCreneau.demandeId),
    db
      .select({
        demandeId: remplacementInvitation.demandeId,
        n: sql<number>`count(*)::int`,
        r: sql<number>`count(${remplacementInvitation.respondedAt})::int`,
      })
      .from(remplacementInvitation)
      .where(inArray(remplacementInvitation.demandeId, ids))
      .groupBy(remplacementInvitation.demandeId),
  ]);
  const nCren = new Map(cren.map((c) => [c.demandeId, c.n]));
  const nInv = new Map(invs.map((c) => [c.demandeId, c]));
  const now = new Date();
  const out = rows.map((r) => ({
    id: r.id,
    date: r.date,
    remplaceLabel: r.remplaceLabel,
    note: r.note,
    statut: derivedStatut(r, now),
    deadline: iso(r.deadline),
    createdAt: r.createdAt.toISOString(),
    decidedAt: iso(r.decidedAt),
    nbCreneaux: nCren.get(r.id) ?? 0,
    nbInvitations: nInv.get(r.id)?.n ?? 0,
    nbReponses: nInv.get(r.id)?.r ?? 0,
  }));
  return opts.statut ? out.filter((d) => d.statut === opts.statut) : out;
}

export type RemplacementInvitationView = {
  id: string;
  destinataire: RemplacementDestinataireRecord;
  sentAt: string | null;
  canaux: string[];
  openedAt: string | null;
  respondedAt: string | null;
  refusTotal: boolean;
  issue: "retenu" | "non_retenu" | "annule" | null;
  notifiedAt: string | null;
  expiresAt: string;
  /** creneauId -> disponible (absent = pas de réponse pour ce créneau). */
  reponses: Record<string, boolean>;
};

export type RemplacementDemandeDetail = {
  id: string;
  date: string;
  remplaceLabel: string;
  remplaceUserId: string | null;
  note: string;
  statut: DemandeStatut;
  deadline: string | null;
  createdBy: string;
  createdAt: string;
  decidedAt: string | null;
  creneaux: Array<
    RemplacementCreneauRecord & {
      /** Destinataires (ids) ayant répondu « disponible » (hors refus total). */
      disponibles: string[];
      attribues: string[];
      couverture: CouvertureCreneau;
    }
  >;
  invitations: RemplacementInvitationView[];
};

function normIssue(s: string | null): RemplacementInvitationView["issue"] {
  return s === "retenu" || s === "non_retenu" || s === "annule" ? s : null;
}

/** Vue complète pour la gestionnaire. Ne contient jamais de jeton. */
export async function getDemandeDetail(id: string): Promise<RemplacementDemandeDetail> {
  const etabId = await requireEtabId();
  const db = ensureDb();
  const d = await loadDemande(etabId, id);
  const creneaux = await db
    .select()
    .from(remplacementCreneau)
    .where(eq(remplacementCreneau.demandeId, d.id))
    .orderBy(asc(remplacementCreneau.ordre));
  const invs = await db
    .select({ inv: remplacementInvitation, dest: remplacementDestinataire })
    .from(remplacementInvitation)
    .innerJoin(remplacementDestinataire, eq(remplacementDestinataire.id, remplacementInvitation.destinataireId))
    .where(eq(remplacementInvitation.demandeId, d.id))
    .orderBy(asc(remplacementDestinataire.displayName));
  const invIds = invs.map((i) => i.inv.id);
  const creneauIds = creneaux.map((c) => c.id);
  const [reps, attrs] = await Promise.all([
    invIds.length
      ? db.select().from(remplacementReponse).where(inArray(remplacementReponse.invitationId, invIds))
      : Promise.resolve([]),
    creneauIds.length
      ? db.select().from(remplacementAttribution).where(inArray(remplacementAttribution.creneauId, creneauIds))
      : Promise.resolve([]),
  ]);
  const refusInv = new Set(invs.filter((i) => i.inv.refusTotal).map((i) => i.inv.id));
  const repByInv = new Map<string, Record<string, boolean>>();
  for (const r of reps) {
    if (refusInv.has(r.invitationId)) continue;
    const m = repByInv.get(r.invitationId) ?? {};
    m[r.creneauId] = r.disponible;
    repByInv.set(r.invitationId, m);
  }
  const destByInv = new Map(invs.map((i) => [i.inv.id, i.dest.id]));
  return {
    id: d.id,
    date: d.date,
    remplaceLabel: d.remplaceLabel,
    remplaceUserId: d.remplaceUserId,
    note: d.note,
    statut: derivedStatut(d),
    deadline: iso(d.deadline),
    createdBy: d.createdBy,
    createdAt: d.createdAt.toISOString(),
    decidedAt: iso(d.decidedAt),
    creneaux: creneaux.map((c) => {
      const disponibles = reps
        .filter((r) => r.creneauId === c.id && r.disponible && !refusInv.has(r.invitationId))
        .map((r) => destByInv.get(r.invitationId))
        .filter((x): x is string => Boolean(x));
      const attribues = attrs.filter((a) => a.creneauId === c.id).map((a) => a.destinataireId);
      return {
        ...mapCreneau(c),
        disponibles,
        attribues,
        couverture: couvertureCreneau({ disponibles: disponibles.length, attribues: attribues.length }),
      };
    }),
    invitations: invs.map(({ inv, dest }) => ({
      id: inv.id,
      destinataire: mapDest(dest),
      sentAt: iso(inv.sentAt),
      canaux: inv.canaux ?? [],
      openedAt: iso(inv.openedAt),
      respondedAt: iso(inv.respondedAt),
      refusTotal: inv.refusTotal,
      issue: normIssue(inv.issue),
      notifiedAt: iso(inv.notifiedAt),
      expiresAt: inv.expiresAt.toISOString(),
      reponses: repByInv.get(inv.id) ?? {},
    })),
  };
}

export type AnnulationNotif = {
  invitationId: string;
  destinataireId: string;
  displayName: string;
  email: string;
  phoneMobile: string | null;
};

/**
 * Annule la demande : toutes les invitations passent à « annule » (retenus compris), les attributions
 * sont supprimées. Renvoie les invitations déjà envoyées, à notifier de l'annulation (notified_at remis à null).
 */
export async function annulerDemande(id: string, _acteur: string): Promise<AnnulationNotif[]> {
  const etabId = await requireEtabId();
  return ensureDb().transaction(async (tx) => {
    // Verrou : deux annulations (ou une décision) simultanées se suivent, le statut est relu ici.
    const [d] = await tx
      .select()
      .from(remplacementDemande)
      .where(and(eq(remplacementDemande.id, id), eq(remplacementDemande.etablissementId, etabId)))
      .for("update");
    if (!d) throw new RemplacementError("Demande introuvable.");
    const versNotifs = async (sent: Array<{ id: string; destinataireId: string }>): Promise<AnnulationNotif[]> => {
      if (!sent.length) return [];
      const dests = await tx
        .select()
        .from(remplacementDestinataire)
        .where(
          inArray(
            remplacementDestinataire.id,
            sent.map((x) => x.destinataireId),
          ),
        );
      const byId = new Map(dests.map((x) => [x.id, x]));
      return sent.flatMap((x) => {
        const dest = byId.get(x.destinataireId);
        return dest ? [{ invitationId: x.id, destinataireId: x.destinataireId, displayName: dest.displayName, email: dest.email, phoneMobile: dest.phoneMobile }] : [];
      });
    };
    if (d.statut === "annulee") {
      // Déjà annulée : rien n'est modifié ; on renvoie ceux qui n'ont pas encore été prévenus (rejeu d'un envoi raté).
      const restants = await tx
        .select({ id: remplacementInvitation.id, destinataireId: remplacementInvitation.destinataireId })
        .from(remplacementInvitation)
        .where(
          and(
            eq(remplacementInvitation.demandeId, d.id),
            eq(remplacementInvitation.issue, "annule"),
            isNotNull(remplacementInvitation.sentAt),
            isNull(remplacementInvitation.notifiedAt),
          ),
        );
      return versNotifs(restants);
    }
    const now = new Date();
    await tx
      .update(remplacementDemande)
      .set({ statut: "annulee", updatedAt: now })
      .where(eq(remplacementDemande.id, d.id));
    const cren = await tx
      .select({ id: remplacementCreneau.id })
      .from(remplacementCreneau)
      .where(eq(remplacementCreneau.demandeId, d.id));
    if (cren.length) {
      await tx.delete(remplacementAttribution).where(
        inArray(
          remplacementAttribution.creneauId,
          cren.map((c) => c.id),
        ),
      );
    }
    await tx.update(remplacementInvitation).set({ issue: "annule" }).where(eq(remplacementInvitation.demandeId, d.id));
    const sent = await tx
      .update(remplacementInvitation)
      .set({ notifiedAt: null })
      .where(and(eq(remplacementInvitation.demandeId, d.id), isNotNull(remplacementInvitation.sentAt)))
      .returning({ id: remplacementInvitation.id, destinataireId: remplacementInvitation.destinataireId });
    return versNotifs(sent);
  });
}

/* ─────────────── Invitations ─────────────── */

export type IssuedInvitation = {
  invitationId: string;
  destinataireId: string;
  displayName: string;
  email: string;
  phoneMobile: string | null;
  /** Jeton EN CLAIR : à envoyer immédiatement, jamais relu ensuite. */
  token: string;
  expiresAt: string;
  /**
   * Invitation déjà envoyée : le nouveau jeton n'est PAS encore enregistré (l'ancien lien reste valable).
   * Il ne le sera, via markInvitationEnvoyee(..., tokenHash), que si un canal a réellement livré.
   */
  dejaEnvoyee: boolean;
  /** Empreinte du nouveau jeton (à passer à markInvitationEnvoyee si dejaEnvoyee). */
  tokenHash: string;
};

/**
 * Crée ou renouvelle les invitations ; les réponses déjà données sont conservées.
 * Jamais envoyée : le jeton est écrit tout de suite. Déjà envoyée : rien n'est écrit (ancien lien intact) ;
 * le nouveau lien n'est activé que par markInvitationEnvoyee avec son empreinte, après une livraison réussie.
 * Le jeton en clair n'est renvoyé qu'ici.
 */
export async function issueInvitations(demandeId: string, destinataireIds: string[]): Promise<IssuedInvitation[]> {
  const etabId = await requireEtabId();
  const db = ensureDb();
  const d = await loadDemande(etabId, demandeId);
  if (derivedStatut(d) !== "ouverte") throw new RemplacementError("Cette demande n'accepte plus d'invitations.");
  const ids = [...new Set(destinataireIds)];
  if (!ids.length) throw new RemplacementError("Choisissez au moins une personne.");
  const dests = await db
    .select()
    .from(remplacementDestinataire)
    .where(
      and(
        inArray(remplacementDestinataire.id, ids),
        eq(remplacementDestinataire.etablissementId, etabId),
        eq(remplacementDestinataire.actif, true),
      ),
    );
  if (dests.length !== ids.length) throw new RemplacementError("Une des personnes choisies n'est plus dans la liste.");
  const expiresAt = computeInvitationExpiry(d.date, d.deadline);
  const out: IssuedInvitation[] = [];
  await db.transaction(async (tx) => {
    const existantes = await tx
      .select({ id: remplacementInvitation.id, destinataireId: remplacementInvitation.destinataireId, sentAt: remplacementInvitation.sentAt })
      .from(remplacementInvitation)
      .where(and(eq(remplacementInvitation.demandeId, d.id), inArray(remplacementInvitation.destinataireId, dests.map((x) => x.id))))
      .for("update");
    const exParDest = new Map(existantes.map((e) => [e.destinataireId, e]));
    for (const dest of dests) {
      const token = generateToken();
      const ex = exParDest.get(dest.id);
      if (ex?.sentAt) {
        out.push({
          invitationId: ex.id,
          destinataireId: dest.id,
          displayName: dest.displayName,
          email: dest.email,
          phoneMobile: dest.phoneMobile,
          token,
          expiresAt: expiresAt.toISOString(),
          dejaEnvoyee: true,
          tokenHash: hashSecret(token),
        });
        continue;
      }
      const [inv] = await tx
        .insert(remplacementInvitation)
        .values({
          demandeId: d.id,
          etablissementId: etabId,
          destinataireId: dest.id,
          tokenHash: hashSecret(token),
          expiresAt,
        })
        .onConflictDoUpdate({
          target: [remplacementInvitation.demandeId, remplacementInvitation.destinataireId],
          set: { tokenHash: hashSecret(token), expiresAt, sentAt: null, canaux: [], notifiedAt: null },
        })
        .returning({ id: remplacementInvitation.id });
      out.push({
        invitationId: inv.id,
        destinataireId: dest.id,
        displayName: dest.displayName,
        email: dest.email,
        phoneMobile: dest.phoneMobile,
        token,
        expiresAt: expiresAt.toISOString(),
        dejaEnvoyee: false,
        tokenHash: hashSecret(token),
      });
    }
  });
  return out;
}

/** Marque l'invitation comme envoyée. Avec tokenHash (renvoi), le nouveau lien remplace l'ancien à ce moment seulement. */
export async function markInvitationEnvoyee(invitationId: string, canaux: string[], tokenHash?: string): Promise<void> {
  const etabId = await requireEtabId();
  await ensureDb()
    .update(remplacementInvitation)
    .set(tokenHash ? { sentAt: new Date(), canaux, tokenHash } : { sentAt: new Date(), canaux })
    .where(and(eq(remplacementInvitation.id, invitationId), eq(remplacementInvitation.etablissementId, etabId)));
}

export async function markInvitationNotifiee(invitationId: string): Promise<void> {
  const etabId = await requireEtabId();
  await ensureDb()
    .update(remplacementInvitation)
    .set({ notifiedAt: new Date() })
    .where(and(eq(remplacementInvitation.id, invitationId), eq(remplacementInvitation.etablissementId, etabId)));
}

/* ─────────────── Page publique (jeton) ─────────────── */

async function resolveInvitation(token: string) {
  if (!isValidInvitationToken(token) || !isDatabaseConfigured()) return null;
  let etabId: string;
  try {
    etabId = await requireEtabId();
  } catch {
    return null;
  }
  const db = getDb();
  const [inv] = await db
    .select()
    .from(remplacementInvitation)
    .where(and(eq(remplacementInvitation.tokenHash, hashSecret(token)), eq(remplacementInvitation.etablissementId, etabId)))
    .limit(1);
  if (!inv) return null;
  const [demande] = await db.select().from(remplacementDemande).where(eq(remplacementDemande.id, inv.demandeId)).limit(1);
  const [dest] = await db
    .select()
    .from(remplacementDestinataire)
    .where(eq(remplacementDestinataire.id, inv.destinataireId))
    .limit(1);
  if (!demande || !dest || !dest.actif) return null;
  return { etabId, inv, demande, dest };
}

export type InvitationPublicView = {
  destinataireNom: string;
  date: string;
  remplaceLabel: string;
  note: string;
  creneaux: Array<{ id: string; debut: string; fin: string; mission: string; lieu: string; disponible: boolean | null }>;
  refusTotal: boolean;
  aRepondu: boolean;
  deadline: string | null;
  expiresAt: string;
  /** ouverte : réponse possible. Sinon l'état à afficher. */
  etat: "ouverte" | "pourvue" | "annulee" | "expiree";
  /** Issue pour cette personne : retenu (même si la demande reste ouverte), non retenu une fois pourvue, annulé. */
  issue: "retenu" | "non_retenu" | "annule" | null;
  /** Créneaux attribués à cette personne (une fois décidé). */
  mesCreneauxIds: string[];
  /** Alias de mesCreneauxIds (ids des créneaux attribués à cette personne). */
  creneauxRetenus: string[];
};

/** Uniquement ce qu'il faut à la page : rien sur les autres répondants. null = jeton inconnu/invalide. */
export async function getInvitationByToken(token: string): Promise<InvitationPublicView | null> {
  const ctx = await resolveInvitation(token);
  if (!ctx) return null;
  const db = getDb();
  const { inv, demande, dest } = ctx;
  const creneaux = await db
    .select()
    .from(remplacementCreneau)
    .where(eq(remplacementCreneau.demandeId, demande.id))
    .orderBy(asc(remplacementCreneau.ordre));
  const reps = await db.select().from(remplacementReponse).where(eq(remplacementReponse.invitationId, inv.id));
  const repMap = new Map(reps.map((r) => [r.creneauId, r.disponible]));
  const now = new Date();
  let etat = derivedStatut(demande, now);
  if (etat === "ouverte" && !invitationValide(inv.expiresAt, now)) etat = "expiree";
  const issueStockee = normIssue(inv.issue);
  // Une personne retenue voit ses créneaux confirmés même si la demande est encore ouverte (décision partielle).
  const issue: InvitationPublicView["issue"] =
    etat === "annulee" ? "annule" : issueStockee === "retenu" ? "retenu" : etat === "pourvue" ? issueStockee : null;
  let mesCreneauxIds: string[] = [];
  if (issue === "retenu" && creneaux.length) {
    const att = await db
      .select({ creneauId: remplacementAttribution.creneauId })
      .from(remplacementAttribution)
      .where(
        and(
          inArray(
            remplacementAttribution.creneauId,
            creneaux.map((c) => c.id),
          ),
          eq(remplacementAttribution.destinataireId, dest.id),
        ),
      );
    mesCreneauxIds = att.map((a) => a.creneauId);
  }
  return {
    destinataireNom: dest.displayName,
    date: demande.date,
    remplaceLabel: demande.remplaceLabel,
    note: demande.note,
    creneaux: creneaux.map((c) => ({
      id: c.id,
      debut: c.debut,
      fin: c.fin,
      mission: c.mission,
      lieu: c.lieu,
      disponible: repMap.has(c.id) ? (repMap.get(c.id) as boolean) : null,
    })),
    refusTotal: inv.refusTotal,
    aRepondu: Boolean(inv.respondedAt),
    deadline: iso(demande.deadline),
    expiresAt: inv.expiresAt.toISOString(),
    etat,
    issue,
    mesCreneauxIds,
    creneauxRetenus: mesCreneauxIds,
  };
}

/** Première ouverture du lien (idempotent, ne remplace pas une date déjà posée). */
export async function marquerOuvert(token: string): Promise<void> {
  const ctx = await resolveInvitation(token);
  if (!ctx || ctx.inv.openedAt) return;
  await getDb()
    .update(remplacementInvitation)
    .set({ openedAt: new Date() })
    .where(and(eq(remplacementInvitation.id, ctx.inv.id), isNull(remplacementInvitation.openedAt)));
}

export type ReponseInput = {
  /** « Je ne peux pas » : annule toutes les disponibilités. */
  refusTotal?: boolean;
  reponses?: Array<{ creneauId: string; disponible: boolean }>;
};

/** Enregistre (ou modifie) la réponse. Refusé si la demande est décidée, annulée ou expirée, ou le lien expiré. */
export async function saveReponse(token: string, input: ReponseInput): Promise<void> {
  const ctx = await resolveInvitation(token);
  if (!ctx) throw new RemplacementError("Lien invalide.");
  const invId = ctx.inv.id;
  const demandeId = ctx.demande.id;
  const db = getDb();
  const creneaux = await db
    .select({ id: remplacementCreneau.id })
    .from(remplacementCreneau)
    .where(eq(remplacementCreneau.demandeId, demandeId));
  const valid = new Set(creneaux.map((c) => c.id));
  const reps = input.reponses ?? [];
  if (!input.refusTotal) {
    if (!reps.length) throw new RemplacementError("Indiquez votre disponibilité.");
    const seen = new Set<string>();
    for (const r of reps) {
      if (!valid.has(r.creneauId) || seen.has(r.creneauId)) throw new RemplacementError("Créneau invalide.");
      seen.add(r.creneauId);
    }
  }
  const now = new Date();
  await db.transaction(async (tx) => {
    // Verrou sur la demande : une décision ou annulation concurrente est vue avant d'écrire.
    const [demande] = await tx
      .select()
      .from(remplacementDemande)
      .where(eq(remplacementDemande.id, demandeId))
      .for("update");
    const [inv] = await tx.select().from(remplacementInvitation).where(eq(remplacementInvitation.id, invId)).limit(1);
    if (!demande || !inv || inv.tokenHash !== hashSecret(token)) {
      throw new RemplacementError("Lien invalide.");
    }
    const blocage = blocageReponse(
      { statut: demande.statut, date: demande.date, deadline: demande.deadline, decidedAt: demande.decidedAt },
      { expiresAt: inv.expiresAt },
      now,
    );
    if (blocage) throw new RemplacementError(blocage);
    // Une personne déjà retenue ne peut plus se retirer ici, ni modifier ses créneaux confirmés.
    let aEcrire = reps;
    if (inv.issue === "retenu") {
      if (input.refusTotal) {
        throw new RemplacementError("Vous êtes déjà retenu(e) : contactez la personne qui gère les remplacements pour vous retirer.");
      }
      const att = await tx
        .select({ creneauId: remplacementAttribution.creneauId })
        .from(remplacementAttribution)
        .where(and(inArray(remplacementAttribution.creneauId, [...valid]), eq(remplacementAttribution.destinataireId, inv.destinataireId)));
      const miens = new Set(att.map((a) => a.creneauId));
      aEcrire = reps.filter((r) => !miens.has(r.creneauId));
      if (!aEcrire.length) throw new RemplacementError("Il n'y a plus de créneau à renseigner.");
    }
    if (input.refusTotal) {
      await tx.delete(remplacementReponse).where(eq(remplacementReponse.invitationId, inv.id));
      await tx
        .update(remplacementInvitation)
        .set({ refusTotal: true, respondedAt: now })
        .where(eq(remplacementInvitation.id, inv.id));
      return;
    }
    await tx
      .insert(remplacementReponse)
      .values(aEcrire.map((r) => ({ invitationId: inv.id, creneauId: r.creneauId, disponible: Boolean(r.disponible), updatedAt: now })))
      .onConflictDoUpdate({
        target: [remplacementReponse.invitationId, remplacementReponse.creneauId],
        set: { disponible: sql`excluded.disponible`, updatedAt: now },
      });
    await tx
      .update(remplacementInvitation)
      .set({ refusTotal: false, respondedAt: now })
      .where(eq(remplacementInvitation.id, inv.id));
  });
}

/* ─────────────── Décision ─────────────── */

export type AttributionInput = { creneauId: string; destinataireId: string };

export type DecisionOutcome = {
  invitationId: string;
  destinataireId: string;
  displayName: string;
  email: string;
  phoneMobile: string | null;
  issue: "retenu" | "non_retenu";
  /** Créneaux attribués à cette personne (vide si non retenue). */
  creneauIds: string[];
  /** Déjà prévenue de cette décision (rien à renvoyer). */
  dejaNotifie: boolean;
  /** Avait été retenue avant cette décision (« non retenu » après coup : toujours prévenue). */
  etaitRetenu: boolean;
};

/**
 * Attribue chaque créneau à une ou plusieurs personnes (toutes déjà invitées), marque les invitations
 * retenu / non_retenu. La demande passe en « pourvue » seulement si TOUS les créneaux ont quelqu'un ; sinon elle
 * reste « ouverte » (les non retenus gardent une issue nulle et peuvent encore répondre). La re-décision est permise.
 * Les invitations jamais envoyées (sent_at null) et non retenues restent sans issue (pas de notification).
 * Renvoie de quoi notifier les personnes concernées.
 */
export async function decider(demandeId: string, attributions: AttributionInput[], acteur: string): Promise<DecisionOutcome[]> {
  const etabId = await requireEtabId();
  const db = ensureDb();
  if (!attributions.length) throw new RemplacementError("Attribuez au moins un créneau.");
  const retenus = new Map<string, string[]>();
  const seen = new Set<string>();
  for (const a of attributions) {
    const key = `${a.creneauId}:${a.destinataireId}`;
    if (seen.has(key)) throw new RemplacementError("Attribution en double.");
    seen.add(key);
    retenus.set(a.destinataireId, [...(retenus.get(a.destinataireId) ?? []), a.creneauId]);
  }
  const now = new Date();
  return db.transaction(async (tx) => {
    const [d] = await tx
      .select()
      .from(remplacementDemande)
      .where(and(eq(remplacementDemande.id, demandeId), eq(remplacementDemande.etablissementId, etabId)))
      .for("update");
    if (!d) throw new RemplacementError("Demande introuvable.");
    // L'heure limite ne bloque que les réponses : on décide jusqu'à la fin du jour de la demande.
    const blocage = blocageDecision({ statut: d.statut, date: d.date }, now);
    if (blocage) throw new RemplacementError(blocage);
    const creneaux = await tx
      .select({ id: remplacementCreneau.id })
      .from(remplacementCreneau)
      .where(eq(remplacementCreneau.demandeId, d.id));
    const validCren = new Set(creneaux.map((c) => c.id));
    const invs = await tx
      .select({ inv: remplacementInvitation, dest: remplacementDestinataire })
      .from(remplacementInvitation)
      .innerJoin(remplacementDestinataire, eq(remplacementDestinataire.id, remplacementInvitation.destinataireId))
      .where(eq(remplacementInvitation.demandeId, d.id));
    const byDest = new Set(invs.map((i) => i.dest.id));
    for (const a of attributions) {
      if (!validCren.has(a.creneauId)) throw new RemplacementError("Créneau invalide.");
      if (!byDest.has(a.destinataireId)) throw new RemplacementError("Cette personne n'a pas été invitée.");
    }
    // Attributions précédentes (par personne) : un changement de créneaux doit re-notifier.
    const avant = new Map<string, string[]>();
    if (creneaux.length) {
      const prev = await tx
        .select({ creneauId: remplacementAttribution.creneauId, destinataireId: remplacementAttribution.destinataireId })
        .from(remplacementAttribution)
        .where(
          inArray(
            remplacementAttribution.creneauId,
            creneaux.map((c) => c.id),
          ),
        );
      for (const p of prev) avant.set(p.destinataireId, [...(avant.get(p.destinataireId) ?? []), p.creneauId]);
      await tx.delete(remplacementAttribution).where(
        inArray(
          remplacementAttribution.creneauId,
          creneaux.map((c) => c.id),
        ),
      );
    }
    const memesCreneaux = (a: string[] = [], b: string[] = []) =>
      a.length === b.length && [...a].sort().join("|") === [...b].sort().join("|");
    await tx
      .insert(remplacementAttribution)
      .values(attributions.map((a) => ({ creneauId: a.creneauId, destinataireId: a.destinataireId, decidedBy: acteur, decidedAt: now })));
    const complete = demandeComplete(
      creneaux.map((c) => c.id),
      attributions.map((a) => a.creneauId),
    );
    const out: DecisionOutcome[] = [];
    for (const { inv, dest } of invs) {
      // Décision partielle : les autres invités gardent « sans issue » (rien de « pourvu » envoyé) ;
      // seule une personne retenue puis retirée devient « non retenu ».
      const etaitRetenu = inv.issue === "retenu";
      const issue: "retenu" | "non_retenu" | null = retenus.has(dest.id)
        ? "retenu"
        : etaitRetenu
          ? "non_retenu"
          : complete && inv.sentAt
            ? "non_retenu"
            : null;
      const inchange = inv.issue === issue && (issue !== "retenu" || memesCreneaux(avant.get(dest.id), retenus.get(dest.id)));
      const notifiedAt = inchange ? inv.notifiedAt : null;
      await tx
        .update(remplacementInvitation)
        .set({ issue, notifiedAt })
        .where(eq(remplacementInvitation.id, inv.id));
      if (issue) {
        out.push({
          invitationId: inv.id,
          destinataireId: dest.id,
          displayName: dest.displayName,
          email: dest.email,
          phoneMobile: dest.phoneMobile,
          issue,
          creneauIds: retenus.get(dest.id) ?? [],
          dejaNotifie: notifiedAt !== null,
          etaitRetenu: etaitRetenu && issue === "non_retenu",
        });
      }
    }
    await tx
      .update(remplacementDemande)
      .set({ statut: complete ? "pourvue" : "ouverte", decidedAt: d.decidedAt ?? now, updatedAt: now })
      .where(eq(remplacementDemande.id, d.id));
    return out;
  });
}

/* ─────────────── Journal SMS ─────────────── */

export type SmsEnvoiLog = {
  finalite: string;
  referenceId?: string | null;
  /** Numéro E.164 : seul un masque est conservé. */
  phone: string;
  segments: number;
  mode: "reel" | "essai";
  statut: "envoye" | "echec" | "non_configure";
  providerId?: string | null;
  erreur?: string | null;
};

/** Journalise un envoi SMS : ni numéro en clair, ni texte du message. */
export async function logSmsEnvoi(entry: SmsEnvoiLog, etablissementId?: string): Promise<void> {
  const etabId = await requireEtabId(etablissementId);
  await ensureDb()
    .insert(smsEnvoi)
    .values({
      etablissementId: etabId,
      finalite: entry.finalite.slice(0, 60),
      referenceId: entry.referenceId ?? null,
      destinataireMasque: maskPhone(entry.phone),
      segments: Math.max(1, Math.floor(entry.segments) || 1),
      mode: entry.mode,
      statut: entry.statut,
      providerId: entry.providerId ?? null,
      erreur: entry.erreur ? entry.erreur.slice(0, 300) : null,
    });
}

/** SMS de test déjà envoyés aujourd'hui (jour de Paris) : par utilisateur (reference_id) et pour l'établissement. */
export async function compterSmsTestDuJour(actorId: string): Promise<{ utilisateur: number; etablissement: number }> {
  const etabId = await requireEtabId();
  const debut = sql`date_trunc('day', now() AT TIME ZONE 'Europe/Paris') AT TIME ZONE 'Europe/Paris'`;
  const [r] = await ensureDb()
    .select({
      etab: sql<number>`count(*)::int`,
      user: sql<number>`(count(*) filter (where ${smsEnvoi.referenceId} = ${actorId}))::int`,
    })
    .from(smsEnvoi)
    .where(and(eq(smsEnvoi.etablissementId, etabId), eq(smsEnvoi.finalite, "remplacement-test"), gte(smsEnvoi.createdAt, debut as unknown as Date)));
  return { utilisateur: r?.user ?? 0, etablissement: r?.etab ?? 0 };
}

/* ─────────────── Relance ─────────────── */

/** Destinataires déjà invités (envoi réussi) qui n'ont pas répondu ni refusé : à relancer. Demande « ouverte » obligatoire. */
export async function listDestinatairesARelancer(demandeId: string): Promise<string[]> {
  const etabId = await requireEtabId();
  const d = await loadDemande(etabId, demandeId);
  if (derivedStatut(d) !== "ouverte") throw new RemplacementError("Cette demande n'accepte plus de relance.");
  const rows = await ensureDb()
    .select({ destinataireId: remplacementInvitation.destinataireId })
    .from(remplacementInvitation)
    .innerJoin(remplacementDestinataire, eq(remplacementDestinataire.id, remplacementInvitation.destinataireId))
    .where(
      and(
        eq(remplacementInvitation.demandeId, d.id),
        eq(remplacementInvitation.etablissementId, etabId),
        isNotNull(remplacementInvitation.sentAt),
        isNull(remplacementInvitation.respondedAt),
        isNull(remplacementInvitation.issue),
        eq(remplacementInvitation.refusTotal, false),
        eq(remplacementDestinataire.actif, true),
      ),
    );
  return rows.map((r) => r.destinataireId);
}
