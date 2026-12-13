import "server-only";

/**
 * Partenariats — parcours : calendrier commun, créneaux du partenaire, dossier famille.
 * Toutes les lectures et écritures sont bornées à l’établissement courant (tenant).
 */
import { and, asc, count, eq, inArray, ne, sql } from "drizzle-orm";
import { getDb, isDatabaseConfigured } from "@/db/index";
import {
  partenariatCreneau,
  partenariatEtape,
  partenariatEvenement,
  partenariatInscription,
  partenariatOffre,
} from "@/db/schema";
import { loadAppConfig } from "@/app/lib/app-config";
import { tenantAbsolutePath } from "@/app/lib/tenant-context";
import {
  logoUrlForKey,
  mapInscription,
  requireEtabId,
  toIso,
} from "@/app/lib/partenariats-db";
import {
  MAX_FAMILY_HASHES,
  OCCUPYING_STATUSES,
  buildToken,
  checkFamilyChoose,
  etapeStates,
  familyCanChange,
  generateSecret,
  hashSecret,
  parseToken,
  verifySecret,
} from "@/app/lib/partenariats-parcours";
import {
  isPaymentStatus,
  isRefundStatus,
  sanitizeTarifs,
  type PartenariatCreneauActor,
  type PartenariatCreneauRecord,
  type PartenariatEtapeRecord,
  type PartenariatFamilyDossier,
  type PartenariatInscriptionRecord,
  type PartenariatPartnerSpace,
  type PartenariatPaymentStatus,
  type PartenariatRefundStatus,
} from "@/app/lib/partenariats-types";

type OffreRow = typeof partenariatOffre.$inferSelect;
type CreneauRow = typeof partenariatCreneau.$inferSelect;
type InscriptionRow = typeof partenariatInscription.$inferSelect;

/** Famille à prévenir après une action (e-mail avec son lien « mon dossier »). */
export type FamilyRecipient = {
  inscriptionId: string;
  parentFirstName: string;
  parentEmail: string;
  eleveFirstName: string;
  eleveLastName: string;
};

function recipientOf(r: InscriptionRow): FamilyRecipient {
  return {
    inscriptionId: r.id,
    parentFirstName: r.parentFirstName,
    parentEmail: r.parentEmail,
    eleveFirstName: r.eleveFirstName,
    eleveLastName: r.eleveLastName,
  };
}

function ensureDb() {
  if (!isDatabaseConfigured()) throw new Error("Base de données non configurée.");
  return getDb();
}

function parseDate(raw: string | null | undefined, label: string): Date {
  const t = Date.parse(String(raw || ""));
  if (!Number.isFinite(t)) throw new Error(`${label} invalide.`);
  return new Date(t);
}

async function schoolName(): Promise<string> {
  try {
    const bundle = await loadAppConfig();
    return bundle.identity.shortName || bundle.identity.name || "";
  } catch {
    return "";
  }
}

async function loadOffre(etabId: string, offreId: string): Promise<OffreRow> {
  const db = ensureDb();
  const [row] = await db
    .select()
    .from(partenariatOffre)
    .where(and(eq(partenariatOffre.id, offreId), eq(partenariatOffre.etablissementId, etabId)))
    .limit(1);
  if (!row) throw new Error("Offre introuvable.");
  return row;
}

/* ─── Liens personnels ─── */

/** Nouveau lien « mon dossier » (les précédents restent valables). Renvoie l’URL absolue. */
export async function issueFamilyLink(inscriptionId: string, etablissementId?: string): Promise<string> {
  const etabId = await requireEtabId(etablissementId);
  const db = ensureDb();
  const secret = generateSecret();
  const h = hashSecret("famille", secret);
  // Ajout atomique : deux envois simultanés gardent chacun leur empreinte ; on garde les plus récentes.
  const updated = await db
    .update(partenariatInscription)
    .set({
      familyTokenHashes: sql`(array_append(${partenariatInscription.familyTokenHashes}, ${h}::text))[greatest(1, cardinality(${partenariatInscription.familyTokenHashes}) + 2 - ${MAX_FAMILY_HASHES}):]`,
    })
    .where(
      and(eq(partenariatInscription.id, inscriptionId), eq(partenariatInscription.etablissementId, etabId)),
    )
    .returning({ id: partenariatInscription.id });
  if (!updated[0]) throw new Error("Inscription introuvable.");
  return tenantAbsolutePath(`/partenariats/dossier/${buildToken(inscriptionId, secret)}`);
}

/** Crée (ou remplace) le lien du partenaire : l’ancien lien cesse aussitôt de fonctionner. */
export async function generatePartnerLink(offreId: string): Promise<string> {
  const etabId = await requireEtabId();
  await loadOffre(etabId, offreId);
  const secret = generateSecret();
  await ensureDb()
    .update(partenariatOffre)
    .set({
      partnerTokenHash: hashSecret("partenaire", secret),
      partnerTokenCreatedAt: new Date(),
      updatedAt: new Date(),
    })
    .where(and(eq(partenariatOffre.id, offreId), eq(partenariatOffre.etablissementId, etabId)));
  return tenantAbsolutePath(`/partenariats/partenaire/${buildToken(offreId, secret)}`);
}

export async function revokePartnerLink(offreId: string): Promise<void> {
  const etabId = await requireEtabId();
  await ensureDb()
    .update(partenariatOffre)
    .set({ partnerTokenHash: null, partnerTokenCreatedAt: null, updatedAt: new Date() })
    .where(and(eq(partenariatOffre.id, offreId), eq(partenariatOffre.etablissementId, etabId)));
}

/**
 * Accès partenaire : lien valide et créneaux activés. Volontairement indépendant de la publication
 * de la fiche (les vols continuent après la clôture des inscriptions). Toute erreur → null.
 */
export async function resolvePartner(token: string): Promise<{ etabId: string; offre: OffreRow } | null> {
  const parsed = parseToken(token);
  if (!parsed || !isDatabaseConfigured()) return null;
  const etabId = await requireEtabId();
  const [offre] = await getDb()
    .select()
    .from(partenariatOffre)
    .where(and(eq(partenariatOffre.id, parsed.id), eq(partenariatOffre.etablissementId, etabId)))
    .limit(1);
  if (!offre || !offre.partnerTokenHash || offre.creneauxEnabled !== 1) return null;
  if (!verifySecret("partenaire", [offre.partnerTokenHash], parsed.secret)) return null;
  return { etabId, offre };
}

/** Accès famille : lien valide pour cette inscription de cet établissement. Toute erreur → null. */
export async function resolveFamily(
  token: string,
): Promise<{ etabId: string; offre: OffreRow; inscription: InscriptionRow } | null> {
  const parsed = parseToken(token);
  if (!parsed || !isDatabaseConfigured()) return null;
  const etabId = await requireEtabId();
  const db = getDb();
  const [inscription] = await db
    .select()
    .from(partenariatInscription)
    .where(
      and(eq(partenariatInscription.id, parsed.id), eq(partenariatInscription.etablissementId, etabId)),
    )
    .limit(1);
  if (!inscription) return null;
  if (!verifySecret("famille", inscription.familyTokenHashes || [], parsed.secret)) return null;
  const [offre] = await db
    .select()
    .from(partenariatOffre)
    .where(and(eq(partenariatOffre.id, inscription.offreId), eq(partenariatOffre.etablissementId, etabId)))
    .limit(1);
  if (!offre) return null;
  return { etabId, offre, inscription };
}

/* ─── Calendrier commun ─── */

function mapEtape(r: typeof partenariatEtape.$inferSelect): PartenariatEtapeRecord {
  return {
    id: r.id,
    offreId: r.offreId,
    title: r.title,
    periodLabel: r.periodLabel || "",
    description: r.description || "",
    sortOrder: r.sortOrder,
  };
}

async function listEtapesFor(etabId: string, offreId: string): Promise<PartenariatEtapeRecord[]> {
  const rows = await ensureDb()
    .select()
    .from(partenariatEtape)
    .where(and(eq(partenariatEtape.etablissementId, etabId), eq(partenariatEtape.offreId, offreId)))
    .orderBy(asc(partenariatEtape.sortOrder), asc(partenariatEtape.createdAt));
  return rows.map(mapEtape);
}

export async function listEtapes(offreId: string): Promise<PartenariatEtapeRecord[]> {
  if (!isDatabaseConfigured()) return [];
  return listEtapesFor(await requireEtabId(), offreId);
}

export type EtapeInput = { title?: string; periodLabel?: string; description?: string; sortOrder?: number };

export async function createEtape(offreId: string, input: EtapeInput): Promise<PartenariatEtapeRecord> {
  const etabId = await requireEtabId();
  await loadOffre(etabId, offreId);
  const db = ensureDb();
  const [max] = await db
    .select({ m: sql<number>`coalesce(max(${partenariatEtape.sortOrder}), 0)` })
    .from(partenariatEtape)
    .where(and(eq(partenariatEtape.etablissementId, etabId), eq(partenariatEtape.offreId, offreId)));
  const [row] = await db
    .insert(partenariatEtape)
    .values({
      etablissementId: etabId,
      offreId,
      title: (input.title || "").trim().slice(0, 200) || "Étape",
      periodLabel: (input.periodLabel || "").trim().slice(0, 80),
      description: (input.description || "").trim().slice(0, 2000),
      sortOrder: Number(max?.m || 0) + 10,
    })
    .returning();
  return mapEtape(row);
}

export async function updateEtape(
  offreId: string,
  etapeId: string,
  input: EtapeInput,
): Promise<PartenariatEtapeRecord> {
  const etabId = await requireEtabId();
  const patch: Partial<typeof partenariatEtape.$inferInsert> = { updatedAt: new Date() };
  if (input.title !== undefined) patch.title = input.title.trim().slice(0, 200) || "Étape";
  if (input.periodLabel !== undefined) patch.periodLabel = input.periodLabel.trim().slice(0, 80);
  if (input.description !== undefined) patch.description = input.description.trim().slice(0, 2000);
  if (input.sortOrder !== undefined && Number.isFinite(input.sortOrder)) {
    patch.sortOrder = Math.round(input.sortOrder);
  }
  const [row] = await ensureDb()
    .update(partenariatEtape)
    .set(patch)
    .where(
      and(
        eq(partenariatEtape.id, etapeId),
        eq(partenariatEtape.offreId, offreId),
        eq(partenariatEtape.etablissementId, etabId),
      ),
    )
    .returning();
  if (!row) throw new Error("Étape introuvable.");
  return mapEtape(row);
}

export async function deleteEtape(offreId: string, etapeId: string): Promise<void> {
  const etabId = await requireEtabId();
  await ensureDb()
    .delete(partenariatEtape)
    .where(
      and(
        eq(partenariatEtape.id, etapeId),
        eq(partenariatEtape.offreId, offreId),
        eq(partenariatEtape.etablissementId, etabId),
      ),
    );
}

/** Fixe l’étape en cours. Renvoie les familles d’inscriptions validées (à prévenir si demandé). */
export async function setCurrentEtape(
  offreId: string,
  etapeId: string | null,
): Promise<{ etape: PartenariatEtapeRecord | null; recipients: FamilyRecipient[]; offreTitle: string }> {
  const etabId = await requireEtabId();
  const offre = await loadOffre(etabId, offreId);
  const db = ensureDb();
  let etape: PartenariatEtapeRecord | null = null;
  if (etapeId) {
    const [row] = await db
      .select()
      .from(partenariatEtape)
      .where(
        and(
          eq(partenariatEtape.id, etapeId),
          eq(partenariatEtape.offreId, offreId),
          eq(partenariatEtape.etablissementId, etabId),
        ),
      )
      .limit(1);
    if (!row) throw new Error("Étape introuvable.");
    etape = mapEtape(row);
  }
  await db
    .update(partenariatOffre)
    .set({ currentEtapeId: etape?.id ?? null, updatedAt: new Date() })
    .where(and(eq(partenariatOffre.id, offreId), eq(partenariatOffre.etablissementId, etabId)));
  const rows = await db
    .select()
    .from(partenariatInscription)
    .where(
      and(
        eq(partenariatInscription.etablissementId, etabId),
        eq(partenariatInscription.offreId, offreId),
        eq(partenariatInscription.status, "validee"),
      ),
    );
  return { etape, recipients: rows.map(recipientOf), offreTitle: offre.title };
}

/* ─── Créneaux ─── */

async function creneauxWithEleves(etabId: string, offreId: string): Promise<PartenariatCreneauRecord[]> {
  const db = ensureDb();
  const rows = await db
    .select()
    .from(partenariatCreneau)
    .where(and(eq(partenariatCreneau.etablissementId, etabId), eq(partenariatCreneau.offreId, offreId)))
    .orderBy(asc(partenariatCreneau.startsAt));
  const ids = rows.map((r) => r.id);
  const booked = ids.length
    ? await db
        .select({
          id: partenariatInscription.id,
          creneauId: partenariatInscription.creneauId,
          first: partenariatInscription.eleveFirstName,
          last: partenariatInscription.eleveLastName,
          classe: partenariatInscription.eleveClasse,
          niveau: partenariatInscription.eleveNiveau,
        })
        .from(partenariatInscription)
        .where(
          and(
            eq(partenariatInscription.etablissementId, etabId),
            inArray(partenariatInscription.creneauId, ids),
            inArray(partenariatInscription.status, OCCUPYING_STATUSES),
          ),
        )
        .orderBy(asc(partenariatInscription.eleveLastName))
    : [];
  return rows.map((r) => ({
    id: r.id,
    offreId: r.offreId,
    startsAt: toIso(r.startsAt) || "",
    endsAt: toIso(r.endsAt),
    places: r.places,
    location: r.location || "",
    notes: r.notes || "",
    status: r.status === "annule" ? "annule" : "ouvert",
    cancelReason: r.cancelReason || "",
    createdBy: r.createdBy === "etablissement" ? "etablissement" : "partenaire",
    eleves: booked
      .filter((b) => b.creneauId === r.id)
      .map((b) => ({
        inscriptionId: b.id,
        name: `${b.first} ${b.last}`.trim(),
        classe: b.classe || b.niveau || "",
      })),
  }));
}

export async function listCreneauxAdmin(offreId: string): Promise<PartenariatCreneauRecord[]> {
  if (!isDatabaseConfigured()) return [];
  return creneauxWithEleves(await requireEtabId(), offreId);
}

export type CreneauInput = {
  startsAt?: string;
  endsAt?: string | null;
  places?: number;
  location?: string;
  notes?: string;
};

function clampPlaces(n: number | undefined, fallback: number): number {
  if (n === undefined || !Number.isFinite(n)) return fallback;
  return Math.min(500, Math.max(1, Math.round(n)));
}

export async function createCreneauFor(
  etabId: string,
  offreId: string,
  input: CreneauInput,
  actor: "partenaire" | "etablissement",
): Promise<void> {
  await loadOffre(etabId, offreId);
  const startsAt = parseDate(input.startsAt, "Date de début");
  const endsAt = input.endsAt ? parseDate(input.endsAt, "Date de fin") : null;
  if (endsAt && endsAt <= startsAt) throw new Error("La fin doit être après le début.");
  await ensureDb()
    .insert(partenariatCreneau)
    .values({
      etablissementId: etabId,
      offreId,
      startsAt,
      endsAt,
      places: clampPlaces(input.places, 1),
      location: (input.location || "").trim().slice(0, 300),
      notes: (input.notes || "").trim().slice(0, 1000),
      createdBy: actor,
    });
}

/**
 * Modifie un créneau. Si l’horaire ou le lieu change, renvoie les familles déjà placées (à prévenir).
 * Le nombre de places ne peut pas descendre sous le nombre d’élèves déjà placés.
 */
export async function updateCreneauFor(
  etabId: string,
  offreId: string,
  creneauId: string,
  input: CreneauInput,
): Promise<{ recipients: FamilyRecipient[]; creneau: CreneauRow }> {
  const db = ensureDb();
  return db.transaction(async (tx) => {
    const [current] = await tx
      .select()
      .from(partenariatCreneau)
      .where(
        and(
          eq(partenariatCreneau.id, creneauId),
          eq(partenariatCreneau.offreId, offreId),
          eq(partenariatCreneau.etablissementId, etabId),
        ),
      )
      .for("update");
    if (!current) throw new Error("Créneau introuvable.");
    if (current.status === "annule") throw new Error("Ce créneau est annulé.");
    const patch: Partial<typeof partenariatCreneau.$inferInsert> = { updatedAt: new Date() };
    if (input.startsAt !== undefined) patch.startsAt = parseDate(input.startsAt, "Date de début");
    if (input.endsAt !== undefined) patch.endsAt = input.endsAt ? parseDate(input.endsAt, "Date de fin") : null;
    const start = patch.startsAt ?? current.startsAt;
    const end = patch.endsAt !== undefined ? patch.endsAt : current.endsAt;
    if (end && end <= start) throw new Error("La fin doit être après le début.");
    if (input.location !== undefined) patch.location = input.location.trim().slice(0, 300);
    if (input.notes !== undefined) patch.notes = input.notes.trim().slice(0, 1000);
    const occupants = await tx
      .select()
      .from(partenariatInscription)
      .where(
        and(
          eq(partenariatInscription.creneauId, creneauId),
          inArray(partenariatInscription.status, OCCUPYING_STATUSES),
        ),
      );
    if (input.places !== undefined) {
      const places = clampPlaces(input.places, current.places);
      if (places < occupants.length) {
        throw new Error(`${occupants.length} élève(s) déjà placé(s) : déplacez-les avant de réduire les places.`);
      }
      patch.places = places;
    }
    const [updated] = await tx
      .update(partenariatCreneau)
      .set(patch)
      .where(eq(partenariatCreneau.id, creneauId))
      .returning();
    const changed =
      updated.startsAt.getTime() !== current.startsAt.getTime() ||
      (updated.endsAt?.getTime() ?? null) !== (current.endsAt?.getTime() ?? null) ||
      updated.location !== current.location;
    return { recipients: changed ? occupants.map(recipientOf) : [], creneau: updated };
  });
}

/** Annule un créneau : les élèves placés redeviennent « à placer ». Renvoie les familles à prévenir. */
export async function cancelCreneauFor(
  etabId: string,
  offreId: string,
  creneauId: string,
  reason: string,
): Promise<{ recipients: FamilyRecipient[]; creneau: CreneauRow }> {
  const db = ensureDb();
  return db.transaction(async (tx) => {
    const [current] = await tx
      .select()
      .from(partenariatCreneau)
      .where(
        and(
          eq(partenariatCreneau.id, creneauId),
          eq(partenariatCreneau.offreId, offreId),
          eq(partenariatCreneau.etablissementId, etabId),
        ),
      )
      .for("update");
    if (!current) throw new Error("Créneau introuvable.");
    if (current.status === "annule") return { recipients: [], creneau: current };
    const occupants = await tx
      .update(partenariatInscription)
      .set({ creneauId: null, creneauSetBy: null, creneauSetAt: null, updatedAt: new Date() })
      .where(
        and(
          eq(partenariatInscription.creneauId, creneauId),
          eq(partenariatInscription.etablissementId, etabId),
        ),
      )
      .returning();
    const [updated] = await tx
      .update(partenariatCreneau)
      .set({ status: "annule", cancelReason: reason.trim().slice(0, 500), updatedAt: new Date() })
      .where(eq(partenariatCreneau.id, creneauId))
      .returning();
    return {
      recipients: occupants.filter((o) => OCCUPYING_STATUSES.includes(o.status as never)).map(recipientOf),
      creneau: updated,
    };
  });
}

/**
 * Place (ou retire, `creneauId` null) un élève. Partenaire et établissement : sans délai.
 * Verrou sur le créneau visé : deux placements simultanés ne dépassent pas le nombre de places.
 */
export async function assignInscriptionFor(
  etabId: string,
  offreId: string,
  inscriptionId: string,
  creneauId: string | null,
  actor: PartenariatCreneauActor,
): Promise<{ recipient: FamilyRecipient; creneau: CreneauRow | null; changed: boolean }> {
  const db = ensureDb();
  return db.transaction(async (tx) => {
    const [ins] = await tx
      .select()
      .from(partenariatInscription)
      .where(
        and(
          eq(partenariatInscription.id, inscriptionId),
          eq(partenariatInscription.offreId, offreId),
          eq(partenariatInscription.etablissementId, etabId),
        ),
      )
      .for("update");
    if (!ins) throw new Error("Inscription introuvable.");
    if (ins.creneauId === creneauId) return { recipient: recipientOf(ins), creneau: null, changed: false };
    let target: CreneauRow | null = null;
    if (creneauId) {
      if (ins.status !== "validee") throw new Error("Seule une inscription validée peut être placée.");
      [target] = await tx
        .select()
        .from(partenariatCreneau)
        .where(
          and(
            eq(partenariatCreneau.id, creneauId),
            eq(partenariatCreneau.offreId, offreId),
            eq(partenariatCreneau.etablissementId, etabId),
          ),
        )
        .for("update");
      if (!target || target.status !== "ouvert") throw new Error("Ce créneau n’est plus disponible.");
      const [taken] = await tx
        .select({ n: count() })
        .from(partenariatInscription)
        .where(
          and(
            eq(partenariatInscription.creneauId, creneauId),
            inArray(partenariatInscription.status, OCCUPYING_STATUSES),
            ne(partenariatInscription.id, inscriptionId),
          ),
        );
      if (Number(taken?.n || 0) >= target.places) throw new Error("Ce créneau est complet.");
    }
    await tx
      .update(partenariatInscription)
      .set({
        creneauId,
        creneauSetBy: creneauId ? actor : null,
        creneauSetAt: creneauId ? new Date() : null,
        updatedAt: new Date(),
      })
      .where(eq(partenariatInscription.id, inscriptionId));
    return { recipient: recipientOf(ins), creneau: target, changed: true };
  });
}

/* ─── Suivi administratif d’une inscription ─── */

export async function updateInscriptionSuivi(
  offreId: string,
  inscriptionId: string,
  input: { paymentStatus?: PartenariatPaymentStatus; refundStatus?: PartenariatRefundStatus; refundLabel?: string },
): Promise<PartenariatInscriptionRecord> {
  const etabId = await requireEtabId();
  const patch: Partial<typeof partenariatInscription.$inferInsert> = { updatedAt: new Date() };
  if (input.paymentStatus !== undefined && isPaymentStatus(input.paymentStatus)) {
    patch.paymentStatus = input.paymentStatus;
  }
  if (input.refundStatus !== undefined && isRefundStatus(input.refundStatus)) {
    patch.refundStatus = input.refundStatus;
  }
  if (input.refundLabel !== undefined) patch.refundLabel = input.refundLabel.trim().slice(0, 120);
  const [row] = await ensureDb()
    .update(partenariatInscription)
    .set(patch)
    .where(
      and(
        eq(partenariatInscription.id, inscriptionId),
        eq(partenariatInscription.offreId, offreId),
        eq(partenariatInscription.etablissementId, etabId),
      ),
    )
    .returning();
  if (!row) throw new Error("Inscription introuvable.");
  return mapInscription(row);
}

/** Familles des inscriptions validées, avec un e-mail (envoi groupé du lien du dossier). */
export async function listValidatedRecipients(offreId: string): Promise<FamilyRecipient[]> {
  const etabId = await requireEtabId();
  const rows = await ensureDb()
    .select()
    .from(partenariatInscription)
    .where(
      and(
        eq(partenariatInscription.etablissementId, etabId),
        eq(partenariatInscription.offreId, offreId),
        eq(partenariatInscription.status, "validee"),
        ne(partenariatInscription.parentEmail, ""),
      ),
    );
  return rows.map(recipientOf);
}

export async function getInscriptionRecipient(
  offreId: string,
  inscriptionId: string,
): Promise<(FamilyRecipient & { status: string }) | null> {
  const etabId = await requireEtabId();
  const [row] = await ensureDb()
    .select()
    .from(partenariatInscription)
    .where(
      and(
        eq(partenariatInscription.id, inscriptionId),
        eq(partenariatInscription.offreId, offreId),
        eq(partenariatInscription.etablissementId, etabId),
      ),
    )
    .limit(1);
  return row ? { ...recipientOf(row), status: row.status } : null;
}

/* ─── Espace partenaire ─── */

export async function getPartnerSpace(token: string): Promise<PartenariatPartnerSpace | null> {
  const access = await resolvePartner(token);
  if (!access) return null;
  const { etabId, offre } = access;
  const creneaux = await creneauxWithEleves(etabId, offre.id);
  const [sans] = await ensureDb()
    .select({ n: count() })
    .from(partenariatInscription)
    .where(
      and(
        eq(partenariatInscription.etablissementId, etabId),
        eq(partenariatInscription.offreId, offre.id),
        eq(partenariatInscription.status, "validee"),
        sql`${partenariatInscription.creneauId} is null`,
      ),
    );
  return {
    schoolName: await schoolName(),
    offreTitle: offre.title,
    partnerLabel: offre.partnerLabel || "",
    creneauxLabel: offre.creneauxLabel || "Créneau",
    elevesSansCreneau: Number(sans?.n || 0),
    creneaux,
  };
}

/* ─── Dossier famille ─── */

export async function getFamilyDossier(token: string): Promise<PartenariatFamilyDossier | null> {
  const access = await resolveFamily(token);
  if (!access) return null;
  const { etabId, offre, inscription } = access;
  const db = ensureDb();
  const now = new Date();
  const deadline = offre.creneauxChangeDeadlineHours ?? 168;
  const creneauxOn = offre.creneauxEnabled === 1;

  const [evenements, etapes, creneaux] = await Promise.all([
    db
      .select()
      .from(partenariatEvenement)
      .where(and(eq(partenariatEvenement.etablissementId, etabId), eq(partenariatEvenement.offreId, offre.id)))
      .orderBy(asc(partenariatEvenement.startsAt)),
    listEtapesFor(etabId, offre.id),
    creneauxOn ? creneauxWithEleves(etabId, offre.id) : Promise.resolve([] as PartenariatCreneauRecord[]),
  ]);
  const states = etapeStates(etapes, offre.currentEtapeId);
  const current = inscription.creneauId ? creneaux.find((c) => c.id === inscription.creneauId) : undefined;
  const canChoose = creneauxOn && inscription.status === "validee";
  const currentLocked =
    current && current.status === "ouvert" && !familyCanChange(current.startsAt, deadline, now);

  return {
    schoolName: await schoolName(),
    offre: {
      title: offre.title,
      slug: offre.slug,
      logoUrl: await logoUrlForKey(offre.logoS3Key),
      shortDescription: offre.shortDescription || "",
      contactName: offre.contactName || "",
      contactRole: offre.contactRole || "",
      contactEmail: offre.contactEmail || "",
      contactPhone: offre.contactPhone || "",
      tarifs: sanitizeTarifs(offre.tarifs),
      creneauxEnabled: creneauxOn,
      creneauxLabel: offre.creneauxLabel || "Créneau",
      creneauxChangeDeadlineHours: deadline,
    },
    inscription: {
      eleveFirstName: inscription.eleveFirstName,
      eleveLastName: inscription.eleveLastName,
      eleveNiveau: inscription.eleveNiveau || "",
      eleveClasse: inscription.eleveClasse || "",
      status: mapInscription(inscription).status,
      paymentStatus: isPaymentStatus(inscription.paymentStatus) ? inscription.paymentStatus : "en_attente",
      refundStatus: isRefundStatus(inscription.refundStatus) ? inscription.refundStatus : "",
      refundLabel: inscription.refundLabel || "",
      createdAt: toIso(inscription.createdAt) || "",
    },
    evenements: evenements.map((e) => ({
      id: e.id,
      title: e.title,
      startsAt: toIso(e.startsAt) || "",
      endsAt: toIso(e.endsAt),
      location: e.location || "",
      notes: e.notes || "",
    })),
    etapes: etapes.map((e, i) => ({
      id: e.id,
      title: e.title,
      periodLabel: e.periodLabel,
      description: e.description,
      state: states[i],
    })),
    creneau:
      current && current.status === "ouvert"
        ? {
            id: current.id,
            startsAt: current.startsAt,
            endsAt: current.endsAt,
            location: current.location,
            notes: current.notes,
            canChange: familyCanChange(current.startsAt, deadline, now),
          }
        : null,
    canChooseCreneau: canChoose && !currentLocked,
    creneauxDisponibles:
      canChoose && !currentLocked
        ? creneaux
            .filter(
              (c) =>
                c.status === "ouvert" &&
                c.id !== inscription.creneauId &&
                familyCanChange(c.startsAt, deadline, now) &&
                c.eleves.length < c.places,
            )
            .map((c) => ({
              id: c.id,
              startsAt: c.startsAt,
              endsAt: c.endsAt,
              location: c.location,
              notes: c.notes,
              placesRemaining: c.places - c.eleves.length,
            }))
        : [],
  };
}

/** La famille choisit, change (`creneauId`) ou libère (`null`) son créneau, dans le délai. */
export async function familySetCreneau(token: string, creneauId: string | null): Promise<void> {
  const access = await resolveFamily(token);
  if (!access) throw new Error("Lien invalide ou expiré.");
  const { etabId, offre, inscription } = access;
  const db = ensureDb();
  const deadline = offre.creneauxChangeDeadlineHours ?? 168;
  const loadCreneau = async (id: string | null) => {
    if (!id) return null;
    const [r] = await db
      .select()
      .from(partenariatCreneau)
      .where(and(eq(partenariatCreneau.id, id), eq(partenariatCreneau.etablissementId, etabId)))
      .limit(1);
    return r ?? null;
  };
  const current = await loadCreneau(inscription.creneauId);
  const currentView = current
    ? { id: current.id, status: current.status, startsAt: current.startsAt.toISOString() }
    : null;
  if (creneauId === null) {
    if (!currentView) return;
    if (offre.creneauxEnabled !== 1 || inscription.status !== "validee") {
      throw new Error("Le créneau ne peut pas être modifié en ligne. Contactez l’établissement.");
    }
    if (currentView.status === "ouvert" && !familyCanChange(currentView.startsAt, deadline)) {
      throw new Error("Votre créneau est trop proche pour être libéré en ligne. Contactez l’établissement.");
    }
  } else {
    const target = await loadCreneau(creneauId);
    const check = checkFamilyChoose({
      creneauxEnabled: offre.creneauxEnabled === 1,
      inscriptionStatus: mapInscription(inscription).status,
      deadlineHours: deadline,
      target: target
        ? { status: target.status, startsAt: target.startsAt.toISOString(), offreId: target.offreId }
        : null,
      offreId: offre.id,
      current: currentView,
      targetId: creneauId,
    });
    if (!check.ok) throw new Error(check.reason);
  }
  await assignInscriptionFor(etabId, offre.id, inscription.id, creneauId, "famille");
}
