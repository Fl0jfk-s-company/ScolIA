import "server-only";

/**
 * Choix de spécialités (enseignements transversaux) — accès base de données.
 * Staff : campagnes, créneaux, QR, suivi. Élève : lien personnel (QR), sans compte.
 */
import { createHash, timingSafeEqual } from "node:crypto";
import { and, asc, eq, inArray, sql } from "drizzle-orm";
import { getDb, isDatabaseConfigured } from "@/db/index";
import { eleve, speCampagne, speChoix, speCreneau, speEleveAcces, speHistorique } from "@/db/schema";
import { requireEtabId } from "@/app/lib/partenariats-db";
import { buildToken, generateSecret, parseToken } from "@/app/lib/partenariats-parcours";
import { drizzleEleveActifPourListes } from "@/app/lib/eleve-actif-scope";
import { tenantAbsolutePath } from "@/app/lib/tenant-context";
import {
  chooseBlockReason,
  dureeForSpe,
  normalizeSpe,
  parseHoraire,
  splitRange,
  validateSelection,
  type SpeSlot,
} from "@/app/lib/spe-choix-rules";

type CampagneRow = typeof speCampagne.$inferSelect;
type CreneauRow = typeof speCreneau.$inferSelect;

function ensureDb() {
  if (!isDatabaseConfigured()) throw new Error("Base de données non configurée.");
  return getDb();
}

const iso = (d: Date) => d.toISOString();

function hashSecret(secret: string): string {
  return createHash("sha256").update(`spe-eleve:${secret}`, "utf8").digest("hex");
}

function sameHash(a: string, b: string): boolean {
  const ba = Buffer.from(a, "hex");
  const bb = Buffer.from(b, "hex");
  return ba.length === bb.length && ba.length > 0 && timingSafeEqual(ba, bb);
}

export type SpeCampagneRecord = {
  id: string;
  title: string;
  description: string;
  classes: string[];
  minChoix: number;
  maxChoix: number;
  deadline: string | null;
  /** Jour de l'événement (AAAA-MM-JJ). */
  eventDate: string | null;
  status: "brouillon" | "ouverte" | "close";
  /** Ouverte aux modifications des élèves en ce moment. */
  editable: boolean;
};

function normStatus(s: string): SpeCampagneRecord["status"] {
  return s === "ouverte" || s === "close" ? s : "brouillon";
}

export function isCampagneEditable(c: Pick<CampagneRow, "status" | "deadline">, now = new Date()): boolean {
  return c.status === "ouverte" && (!c.deadline || c.deadline.getTime() > now.getTime());
}

function mapCampagne(c: CampagneRow): SpeCampagneRecord {
  return {
    id: c.id,
    title: c.title,
    description: c.description,
    classes: c.classes ?? [],
    minChoix: c.minChoix,
    maxChoix: c.maxChoix,
    deadline: c.deadline ? iso(c.deadline) : null,
    eventDate: c.eventDate ?? null,
    status: normStatus(c.status),
    editable: isCampagneEditable(c),
  };
}

async function log(
  etabId: string,
  campagneId: string,
  eleveId: string | null,
  action: string,
  detail: string,
  acteur: string,
) {
  await ensureDb().insert(speHistorique).values({ etablissementId: etabId, campagneId, eleveId, action, detail, acteur });
}

/* ─────────────── Staff : campagnes ─────────────── */

export type CampagneInput = {
  title?: string;
  description?: string;
  classes?: string[];
  minChoix?: number;
  maxChoix?: number;
  deadline?: string | null;
  eventDate?: string | null;
  status?: string;
};

function cleanEventDate(raw: string | null | undefined): string | null {
  if (!raw) return null;
  if (!/^\d{4}-\d{2}-\d{2}$/.test(raw) || !Number.isFinite(Date.parse(raw))) throw new Error("Date de l'événement invalide.");
  return raw;
}

function clampChoix(n: unknown, fallback: number): number {
  const v = Math.floor(Number(n));
  return Number.isFinite(v) ? Math.min(20, Math.max(1, v)) : fallback;
}

export async function listCampagnes(): Promise<SpeCampagneRecord[]> {
  const etabId = await requireEtabId();
  const rows = await ensureDb()
    .select()
    .from(speCampagne)
    .where(eq(speCampagne.etablissementId, etabId))
    .orderBy(asc(speCampagne.createdAt));
  return rows.map(mapCampagne);
}

async function loadCampagne(etabId: string, id: string): Promise<CampagneRow> {
  const [row] = await ensureDb()
    .select()
    .from(speCampagne)
    .where(and(eq(speCampagne.id, id), eq(speCampagne.etablissementId, etabId)))
    .limit(1);
  if (!row) throw new Error("Campagne introuvable.");
  return row;
}

export async function createCampagne(input: CampagneInput): Promise<SpeCampagneRecord> {
  const etabId = await requireEtabId();
  const title = String(input.title || "").trim().slice(0, 200);
  if (!title) throw new Error("Le titre est obligatoire.");
  const min = clampChoix(input.minChoix, 4);
  const max = Math.max(min, clampChoix(input.maxChoix, min));
  const [row] = await ensureDb()
    .insert(speCampagne)
    .values({
      etablissementId: etabId,
      title,
      description: String(input.description || "").trim().slice(0, 2000),
      classes: (input.classes || []).map((c) => String(c).trim()).filter(Boolean),
      minChoix: min,
      maxChoix: max,
      deadline: input.deadline ? new Date(input.deadline) : null,
      eventDate: cleanEventDate(input.eventDate),
    })
    .returning();
  return mapCampagne(row);
}

export async function updateCampagne(id: string, input: CampagneInput): Promise<SpeCampagneRecord> {
  const etabId = await requireEtabId();
  const cur = await loadCampagne(etabId, id);
  const patch: Partial<typeof speCampagne.$inferInsert> = { updatedAt: new Date() };
  if (input.title !== undefined) {
    const t = input.title.trim().slice(0, 200);
    if (!t) throw new Error("Le titre est obligatoire.");
    patch.title = t;
  }
  if (input.description !== undefined) patch.description = input.description.trim().slice(0, 2000);
  if (input.classes !== undefined) patch.classes = input.classes.map((c) => String(c).trim()).filter(Boolean);
  const min = input.minChoix !== undefined ? clampChoix(input.minChoix, cur.minChoix) : cur.minChoix;
  const max = input.maxChoix !== undefined ? clampChoix(input.maxChoix, cur.maxChoix) : cur.maxChoix;
  if (max < min) throw new Error("Le maximum ne peut pas être inférieur au minimum.");
  patch.minChoix = min;
  patch.maxChoix = max;
  if (input.deadline !== undefined) patch.deadline = input.deadline ? new Date(input.deadline) : null;
  if (input.eventDate !== undefined) patch.eventDate = cleanEventDate(input.eventDate);
  if (input.status !== undefined) {
    if (!["brouillon", "ouverte", "close"].includes(input.status)) throw new Error("Statut invalide.");
    patch.status = input.status;
  }
  const [row] = await ensureDb()
    .update(speCampagne)
    .set(patch)
    .where(and(eq(speCampagne.id, id), eq(speCampagne.etablissementId, etabId)))
    .returning();
  return mapCampagne(row);
}

export async function deleteCampagne(id: string): Promise<void> {
  const etabId = await requireEtabId();
  await loadCampagne(etabId, id);
  await ensureDb()
    .delete(speCampagne)
    .where(and(eq(speCampagne.id, id), eq(speCampagne.etablissementId, etabId)));
}

/** Classes des élèves actifs (pour cibler la campagne). */
export async function listClassesActives(): Promise<string[]> {
  const etabId = await requireEtabId();
  const rows = await ensureDb()
    .selectDistinct({ classe: eleve.classe })
    .from(eleve)
    .where(and(eq(eleve.etablissementId, etabId), drizzleEleveActifPourListes()));
  return rows
    .map((r) => (r.classe || "").trim())
    .filter(Boolean)
    .sort((a, b) => a.localeCompare(b, "fr", { numeric: true }));
}

/* ─────────────── Staff : créneaux ─────────────── */

export type CreneauInput = {
  spe: string;
  prof?: string;
  startsAt: string;
  endsAt: string;
  places?: number;
  location?: string;
};

function parseDate(raw: string, label: string): Date {
  const t = Date.parse(raw);
  if (!Number.isFinite(t)) throw new Error(`${label} invalide.`);
  return new Date(t);
}

function toCreneauValues(etabId: string, campagneId: string, c: CreneauInput) {
  const spe = c.spe.trim().replace(/\s+/g, " ").slice(0, 60);
  if (!spe) throw new Error("La spécialité est obligatoire.");
  const startsAt = parseDate(c.startsAt, "Début");
  const endsAt = parseDate(c.endsAt, "Fin");
  if (endsAt <= startsAt) throw new Error("La fin doit être après le début.");
  const places = Math.floor(Number(c.places ?? 8));
  if (!Number.isFinite(places) || places < 1 || places > 500) throw new Error("Nombre de places invalide (1 à 500).");
  return {
    etablissementId: etabId,
    campagneId,
    spe,
    prof: (c.prof || "").trim().slice(0, 120),
    startsAt,
    endsAt,
    places,
    location: (c.location || "").trim().slice(0, 120),
  };
}

export async function addCreneaux(campagneId: string, inputs: CreneauInput[]): Promise<number> {
  const etabId = await requireEtabId();
  await loadCampagne(etabId, campagneId);
  if (inputs.length === 0) return 0;
  if (inputs.length > 600) throw new Error("Trop de créneaux d'un coup (600 maximum).");
  const values = inputs.map((c) => toCreneauValues(etabId, campagneId, c));
  await ensureDb().insert(speCreneau).values(values);
  return values.length;
}

export async function updateCreneau(
  campagneId: string,
  creneauId: string,
  input: Partial<CreneauInput>,
): Promise<void> {
  const etabId = await requireEtabId();
  const db = ensureDb();
  await db.transaction(async (tx) => {
    const [cur] = await tx
      .select()
      .from(speCreneau)
      .where(
        and(
          eq(speCreneau.id, creneauId),
          eq(speCreneau.campagneId, campagneId),
          eq(speCreneau.etablissementId, etabId),
        ),
      )
      .for("update");
    if (!cur) throw new Error("Créneau introuvable.");
    const next = toCreneauValues(etabId, campagneId, {
      spe: input.spe ?? cur.spe,
      prof: input.prof ?? cur.prof,
      startsAt: input.startsAt ?? iso(cur.startsAt),
      endsAt: input.endsAt ?? iso(cur.endsAt),
      places: input.places ?? cur.places,
      location: input.location ?? cur.location,
    });
    const placed = await tx.select({ id: speChoix.id }).from(speChoix).where(eq(speChoix.creneauId, creneauId));
    if (next.places < placed.length) {
      throw new Error(`${placed.length} élève(s) déjà inscrits : retirez-en avant de réduire les places.`);
    }
    if (placed.length > 0 && normalizeSpe(next.spe) !== normalizeSpe(cur.spe)) {
      throw new Error("Des élèves sont déjà inscrits : on ne peut plus changer la spécialité de ce créneau.");
    }
    await tx.update(speCreneau).set({
      spe: next.spe,
      prof: next.prof,
      startsAt: next.startsAt,
      endsAt: next.endsAt,
      places: next.places,
      location: next.location,
    }).where(eq(speCreneau.id, creneauId));
    if (placed.length > 0) {
      await tx
        .update(speEleveAcces)
        .set({ validatedAt: null, updatedAt: new Date() })
        .where(
          and(
            eq(speEleveAcces.campagneId, campagneId),
            inArray(
              speEleveAcces.eleveId,
              (await tx.select({ e: speChoix.eleveId }).from(speChoix).where(eq(speChoix.creneauId, creneauId))).map((r) => r.e),
            ),
          ),
        );
    }
  });
}

/** Supprime un créneau. S'il a des inscrits : refus, sauf `force` (leur validation est alors levée). */
export async function deleteCreneau(campagneId: string, creneauId: string, force: boolean): Promise<number> {
  const etabId = await requireEtabId();
  const db = ensureDb();
  return db.transaction(async (tx) => {
    const [cur] = await tx
      .select()
      .from(speCreneau)
      .where(
        and(
          eq(speCreneau.id, creneauId),
          eq(speCreneau.campagneId, campagneId),
          eq(speCreneau.etablissementId, etabId),
        ),
      )
      .for("update");
    if (!cur) throw new Error("Créneau introuvable.");
    const placed = await tx.select({ e: speChoix.eleveId }).from(speChoix).where(eq(speChoix.creneauId, creneauId));
    if (placed.length > 0 && !force) {
      throw new Error(`${placed.length} élève(s) inscrits sur ce créneau. Confirmez pour les en retirer.`);
    }
    if (placed.length > 0) {
      await tx
        .update(speEleveAcces)
        .set({ validatedAt: null, updatedAt: new Date() })
        .where(
          and(
            eq(speEleveAcces.campagneId, campagneId),
            inArray(speEleveAcces.eleveId, placed.map((p) => p.e)),
          ),
        );
    }
    await tx.delete(speCreneau).where(eq(speCreneau.id, creneauId));
    return placed.length;
  });
}

export type ImportRow = { prof: string; spe: string; horaire: string };

/**
 * Transforme des lignes « professeur / spé / horaire » (ex. issues d'un Excel) en créneaux
 * découpés. `date` = jour (AAAA-MM-JJ) ; `utcOffsetMinutes` = décalage du navigateur du staff
 * (heure locale → UTC), ex. -60 en hiver à Paris.
 */
export function planImport(
  rows: ImportRow[],
  opts: { date: string; dureeMin: number; dureeParSpe: Record<string, number>; places: number; utcOffsetMinutes: number },
): { creneaux: CreneauInput[]; erreurs: string[] } {
  const creneaux: CreneauInput[] = [];
  const erreurs: string[] = [];
  const base = Date.parse(`${opts.date}T00:00:00Z`);
  if (!Number.isFinite(base)) return { creneaux, erreurs: ["Date invalide."] };
  for (const [i, r] of rows.entries()) {
    const spe = r.spe.trim();
    const h = parseHoraire(r.horaire);
    if (!spe || !h) {
      erreurs.push(`Ligne ${i + 1} ignorée (${r.prof || "?"} · ${r.spe || "?"} · ${r.horaire || "?"}).`);
      continue;
    }
    const duree = dureeForSpe(spe, opts.dureeMin, opts.dureeParSpe);
    const parts = splitRange(h.start, h.end, duree);
    if (parts.length === 0) {
      erreurs.push(`Ligne ${i + 1} : plage trop courte pour ${duree} min (${r.prof} · ${spe}).`);
      continue;
    }
    for (const p of parts) {
      creneaux.push({
        spe,
        prof: r.prof.trim(),
        startsAt: new Date(base + (p.start + opts.utcOffsetMinutes) * 60000).toISOString(),
        endsAt: new Date(base + (p.end + opts.utcOffsetMinutes) * 60000).toISOString(),
        places: opts.places,
      });
    }
  }
  return { creneaux, erreurs };
}

/* ─────────────── Staff : suivi ─────────────── */

export type SpeCreneauView = {
  id: string;
  spe: string;
  prof: string;
  startsAt: string;
  endsAt: string;
  places: number;
  location: string;
  inscrits: number;
};

export type SpeEleveView = {
  id: string;
  nom: string;
  prenom: string;
  classe: string;
  nbChoix: number;
  valide: boolean;
  qrEmis: boolean;
};

export type SpeOverview = {
  campagne: SpeCampagneRecord;
  creneaux: SpeCreneauView[];
  eleves: SpeEleveView[];
  /** créneau → élèves inscrits (nom, prénom, classe). */
  inscritsParCreneau: Record<string, Array<{ eleveId: string; choixId: string; nom: string; prenom: string; classe: string }>>;
};

async function eligibleEleves(etabId: string, campagne: CampagneRow) {
  if (campagne.classes.length === 0) return [];
  return ensureDb()
    .select({ id: eleve.id, nom: eleve.nom, prenom: eleve.prenom, classe: eleve.classe })
    .from(eleve)
    .where(
      and(
        eq(eleve.etablissementId, etabId),
        inArray(eleve.classe, campagne.classes),
        drizzleEleveActifPourListes(),
      ),
    )
    .orderBy(asc(eleve.classe), asc(eleve.nom), asc(eleve.prenom));
}

export async function getOverview(campagneId: string): Promise<SpeOverview> {
  const etabId = await requireEtabId();
  const db = ensureDb();
  const campagne = await loadCampagne(etabId, campagneId);
  const [creneaux, choix, acces, eleves] = await Promise.all([
    db.select().from(speCreneau).where(eq(speCreneau.campagneId, campagneId)).orderBy(asc(speCreneau.spe), asc(speCreneau.startsAt)),
    db.select().from(speChoix).where(eq(speChoix.campagneId, campagneId)),
    db.select().from(speEleveAcces).where(eq(speEleveAcces.campagneId, campagneId)),
    eligibleEleves(etabId, campagne),
  ]);
  const byEleve = new Map(eleves.map((e) => [e.id, e]));
  const counts = new Map<string, number>();
  const parCreneau: SpeOverview["inscritsParCreneau"] = {};
  const nbParEleve = new Map<string, number>();
  for (const c of choix) {
    counts.set(c.creneauId, (counts.get(c.creneauId) ?? 0) + 1);
    nbParEleve.set(c.eleveId, (nbParEleve.get(c.eleveId) ?? 0) + 1);
    const e = byEleve.get(c.eleveId);
    (parCreneau[c.creneauId] ||= []).push({
      eleveId: c.eleveId,
      choixId: c.id,
      nom: e?.nom ?? "(ancien élève)",
      prenom: e?.prenom ?? "",
      classe: e?.classe ?? "",
    });
  }
  const accesBy = new Map(acces.map((a) => [a.eleveId, a]));
  return {
    campagne: mapCampagne(campagne),
    creneaux: creneaux.map((c) => ({
      id: c.id,
      spe: c.spe,
      prof: c.prof,
      startsAt: iso(c.startsAt),
      endsAt: iso(c.endsAt),
      places: c.places,
      location: c.location,
      inscrits: counts.get(c.id) ?? 0,
    })),
    eleves: eleves.map((e) => {
      const a = accesBy.get(e.id);
      return {
        id: e.id,
        nom: e.nom,
        prenom: e.prenom,
        classe: e.classe || "",
        nbChoix: nbParEleve.get(e.id) ?? 0,
        valide: Boolean(a?.validatedAt),
        qrEmis: Boolean(a?.tokenHash),
      };
    }),
    inscritsParCreneau: parCreneau,
  };
}

/** Retrait d'un choix par un adulte (la validation de l'élève est levée). */
export async function staffRemoveChoix(campagneId: string, choixId: string, acteur: string): Promise<void> {
  const etabId = await requireEtabId();
  const db = ensureDb();
  await loadCampagne(etabId, campagneId);
  await db.transaction(async (tx) => {
    const [row] = await tx
      .delete(speChoix)
      .where(and(eq(speChoix.id, choixId), eq(speChoix.campagneId, campagneId), eq(speChoix.etablissementId, etabId)))
      .returning();
    if (!row) throw new Error("Choix introuvable.");
    await tx
      .update(speEleveAcces)
      .set({ validatedAt: null, updatedAt: new Date() })
      .where(and(eq(speEleveAcces.campagneId, campagneId), eq(speEleveAcces.eleveId, row.eleveId)));
    await tx.insert(speHistorique).values({
      etablissementId: etabId,
      campagneId,
      eleveId: row.eleveId,
      action: "staff_retirer",
      detail: row.spe,
      acteur,
    });
  });
}

/* ─────────────── Staff : QR (accès personnels) ─────────────── */

export type IssuedLink = { eleveId: string; nom: string; prenom: string; classe: string; url: string };

/**
 * Émet un nouveau lien personnel (QR) par élève ciblé ; l'ancien cesse de fonctionner.
 * `onlyMissing` : ne touche pas aux élèves qui ont déjà un QR.
 */
export async function issueEleveLinks(
  campagneId: string,
  opts: { classes?: string[]; eleveIds?: string[]; onlyMissing: boolean },
  acteur: string,
): Promise<IssuedLink[]> {
  const etabId = await requireEtabId();
  const db = ensureDb();
  const campagne = await loadCampagne(etabId, campagneId);
  let targets = await eligibleEleves(etabId, campagne);
  if (opts.classes?.length) targets = targets.filter((e) => opts.classes!.includes(e.classe || ""));
  if (opts.eleveIds?.length) targets = targets.filter((e) => opts.eleveIds!.includes(e.id));
  const existing = await db.select().from(speEleveAcces).where(eq(speEleveAcces.campagneId, campagneId));
  const hasToken = new Set(existing.filter((a) => a.tokenHash).map((a) => a.eleveId));
  if (opts.onlyMissing) targets = targets.filter((e) => !hasToken.has(e.id));
  const out: IssuedLink[] = [];
  for (const e of targets) {
    const secret = generateSecret();
    // Le jeton embarque l'id de l'accès : on le fixe en base d'abord (upsert).
    const [acc] = await db
      .insert(speEleveAcces)
      .values({
        etablissementId: etabId,
        campagneId,
        eleveId: e.id,
        tokenHash: hashSecret(secret),
        tokenIssuedAt: new Date(),
      })
      .onConflictDoUpdate({
        target: [speEleveAcces.campagneId, speEleveAcces.eleveId],
        set: { tokenHash: hashSecret(secret), tokenIssuedAt: new Date(), updatedAt: new Date() },
      })
      .returning({ id: speEleveAcces.id });
    out.push({
      eleveId: e.id,
      nom: e.nom,
      prenom: e.prenom,
      classe: e.classe || "",
      url: await tenantAbsolutePath(`/choix-specialites/${buildToken(acc.id, secret)}`),
    });
  }
  if (out.length > 0) await log(etabId, campagneId, null, "qr", `${out.length} QR émis`, acteur);
  return out;
}

/* ─────────────── Élève (lien personnel) ─────────────── */

async function resolveEleve(token: string) {
  const parsed = parseToken(token);
  if (!parsed || !isDatabaseConfigured()) return null;
  const etabId = await requireEtabId();
  const db = getDb();
  const [acc] = await db
    .select()
    .from(speEleveAcces)
    .where(and(eq(speEleveAcces.id, parsed.id), eq(speEleveAcces.etablissementId, etabId)))
    .limit(1);
  if (!acc?.tokenHash || !sameHash(acc.tokenHash, hashSecret(parsed.secret))) return null;
  const [campagne] = await db.select().from(speCampagne).where(eq(speCampagne.id, acc.campagneId)).limit(1);
  const [el] = await db.select().from(eleve).where(eq(eleve.id, acc.eleveId)).limit(1);
  // Un QR émis avant l'ouverture reste valable : la page l'annonce (voir getEleveDossier).
  if (!campagne || !el) return null;
  return { etabId, acc, campagne, eleve: el };
}

export type SpeEleveCreneau = SpeCreneauView & {
  choisi: boolean;
  /** Raison pour laquelle l'élève ne peut pas le prendre maintenant (null = possible). */
  blocage: string | null;
};

export type SpeEleveDossier = {
  campagne: SpeCampagneRecord;
  eleve: { prenom: string; classe: string };
  valide: boolean;
  nbChoix: number;
  creneaux: SpeEleveCreneau[];
};

export async function getEleveDossier(token: string): Promise<SpeEleveDossier | null> {
  const access = await resolveEleve(token);
  if (!access) return null;
  const { etabId, acc, campagne, eleve: el } = access;
  const db = getDb();
  const [creneaux, mesChoix, tous] = await Promise.all([
    db.select().from(speCreneau).where(eq(speCreneau.campagneId, campagne.id)).orderBy(asc(speCreneau.startsAt), asc(speCreneau.spe)),
    db.select().from(speChoix).where(and(eq(speChoix.campagneId, campagne.id), eq(speChoix.eleveId, el.id))),
    db.select({ c: speChoix.creneauId, n: sql<number>`count(*)::int` }).from(speChoix).where(eq(speChoix.campagneId, campagne.id)).groupBy(speChoix.creneauId),
  ]);
  const counts = new Map(tous.map((r) => [r.c, r.n]));
  const mine = new Set(mesChoix.map((c) => c.creneauId));
  const asSlot = (c: CreneauRow): SpeSlot => ({ id: c.id, spe: c.spe, startsAt: iso(c.startsAt), endsAt: iso(c.endsAt) });
  const current = creneaux.filter((c) => mine.has(c.id)).map(asSlot);
  const editable = isCampagneEditable(campagne);
  void etabId;
  return {
    campagne: mapCampagne(campagne),
    eleve: { prenom: el.prenom, classe: el.classe || "" },
    valide: Boolean(acc.validatedAt),
    nbChoix: mine.size,
    // Brouillon : les créneaux peuvent encore changer, on ne les montre pas.
    creneaux: (campagne.status === "brouillon" ? [] : creneaux).map((c) => {
      const inscrits = counts.get(c.id) ?? 0;
      const choisi = mine.has(c.id);
      let blocage: string | null = null;
      if (!choisi) {
        if (!editable) blocage = "Les choix sont fermés.";
        else if (inscrits >= c.places) blocage = "Complet.";
        else blocage = chooseBlockReason(current, asSlot(c), { maxChoix: campagne.maxChoix });
      }
      return {
        id: c.id,
        spe: c.spe,
        prof: c.prof,
        startsAt: iso(c.startsAt),
        endsAt: iso(c.endsAt),
        places: c.places,
        location: c.location,
        inscrits,
        choisi,
        blocage,
      };
    }),
  };
}

export async function eleveChoose(token: string, creneauId: string): Promise<void> {
  const access = await resolveEleve(token);
  if (!access) throw new Error("Lien invalide ou expiré.");
  const { etabId, acc, campagne, eleve: el } = access;
  if (!isCampagneEditable(campagne)) throw new Error("Les choix sont fermés.");
  await ensureDb().transaction(async (tx) => {
    // Sérialise les actions d'un même élève, puis verrouille le créneau (places).
    await tx.select({ id: speEleveAcces.id }).from(speEleveAcces).where(eq(speEleveAcces.id, acc.id)).for("update");
    const [cr] = await tx
      .select()
      .from(speCreneau)
      .where(and(eq(speCreneau.id, creneauId), eq(speCreneau.campagneId, campagne.id)))
      .for("update");
    if (!cr) throw new Error("Créneau introuvable.");
    const mineRows = await tx
      .select({ c: speCreneau })
      .from(speChoix)
      .innerJoin(speCreneau, eq(speCreneau.id, speChoix.creneauId))
      .where(and(eq(speChoix.campagneId, campagne.id), eq(speChoix.eleveId, el.id)));
    const current: SpeSlot[] = mineRows.map(({ c }) => ({ id: c.id, spe: c.spe, startsAt: iso(c.startsAt), endsAt: iso(c.endsAt) }));
    const reason = chooseBlockReason(current, { id: cr.id, spe: cr.spe, startsAt: iso(cr.startsAt), endsAt: iso(cr.endsAt) }, { maxChoix: campagne.maxChoix });
    if (reason) throw new Error(reason);
    const [{ n }] = await tx.select({ n: sql<number>`count(*)::int` }).from(speChoix).where(eq(speChoix.creneauId, cr.id));
    if (n >= cr.places) throw new Error("Ce créneau est complet.");
    await tx.insert(speChoix).values({
      etablissementId: etabId,
      campagneId: campagne.id,
      eleveId: el.id,
      creneauId: cr.id,
      spe: normalizeSpe(cr.spe),
    });
    await tx.update(speEleveAcces).set({ validatedAt: null, updatedAt: new Date() }).where(eq(speEleveAcces.id, acc.id));
    await tx.insert(speHistorique).values({
      etablissementId: etabId,
      campagneId: campagne.id,
      eleveId: el.id,
      action: "choisir",
      detail: `${cr.spe} ${iso(cr.startsAt)}`,
      acteur: "eleve",
    });
  });
}

export async function eleveRemove(token: string, creneauId: string): Promise<void> {
  const access = await resolveEleve(token);
  if (!access) throw new Error("Lien invalide ou expiré.");
  const { etabId, acc, campagne, eleve: el } = access;
  if (!isCampagneEditable(campagne)) throw new Error("Les choix sont fermés.");
  await ensureDb().transaction(async (tx) => {
    await tx.select({ id: speEleveAcces.id }).from(speEleveAcces).where(eq(speEleveAcces.id, acc.id)).for("update");
    const [row] = await tx
      .delete(speChoix)
      .where(and(eq(speChoix.campagneId, campagne.id), eq(speChoix.eleveId, el.id), eq(speChoix.creneauId, creneauId)))
      .returning();
    if (!row) return;
    await tx.update(speEleveAcces).set({ validatedAt: null, updatedAt: new Date() }).where(eq(speEleveAcces.id, acc.id));
    await tx.insert(speHistorique).values({
      etablissementId: etabId,
      campagneId: campagne.id,
      eleveId: el.id,
      action: "retirer",
      detail: row.spe,
      acteur: "eleve",
    });
  });
}

/** Valide la sélection (bloqué sous le minimum) ou, avec `valider=false`, la rouvre à la modification. */
export async function eleveSetValidation(token: string, valider: boolean): Promise<void> {
  const access = await resolveEleve(token);
  if (!access) throw new Error("Lien invalide ou expiré.");
  const { etabId, acc, campagne, eleve: el } = access;
  if (!isCampagneEditable(campagne)) throw new Error("Les choix sont fermés.");
  await ensureDb().transaction(async (tx) => {
    await tx.select({ id: speEleveAcces.id }).from(speEleveAcces).where(eq(speEleveAcces.id, acc.id)).for("update");
    if (valider) {
      const rows = await tx
        .select({ c: speCreneau })
        .from(speChoix)
        .innerJoin(speCreneau, eq(speCreneau.id, speChoix.creneauId))
        .where(and(eq(speChoix.campagneId, campagne.id), eq(speChoix.eleveId, el.id)));
      const slots: SpeSlot[] = rows.map(({ c }) => ({ id: c.id, spe: c.spe, startsAt: iso(c.startsAt), endsAt: iso(c.endsAt) }));
      const res = validateSelection(slots, { minChoix: campagne.minChoix, maxChoix: campagne.maxChoix });
      if (!res.ok) throw new Error(res.reason);
    }
    await tx
      .update(speEleveAcces)
      .set({ validatedAt: valider ? new Date() : null, updatedAt: new Date() })
      .where(eq(speEleveAcces.id, acc.id));
    await tx.insert(speHistorique).values({
      etablissementId: etabId,
      campagneId: campagne.id,
      eleveId: el.id,
      action: valider ? "valider" : "devalider",
      detail: "",
      acteur: "eleve",
    });
  });
}

/** Message d'erreur sûr pour l'élève (les erreurs métier sont en français ; le reste est masqué). */
export function publicSpeError(e: unknown): string {
  const msg = e instanceof Error ? e.message : "";
  if (/duplicate key|unique/i.test(msg)) return "Ce choix n'est plus possible (spécialité déjà prise).";
  return msg && !/sql|relation|column|connect/i.test(msg) ? msg : "Action impossible pour le moment.";
}
