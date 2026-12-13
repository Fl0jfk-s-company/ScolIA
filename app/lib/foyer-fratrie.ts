import "server-only";

import { and, asc, eq, inArray, ne, or, sql } from "drizzle-orm";
import { getDb } from "@/db/index";
import {
  eleve,
  eleveFoyerLink,
  encaissement,
  facture,
  familleNotif,
  familleThread,
  foyer,
  foyerFacturation,
  foyerResponsable,
} from "@/db/schema";
import { isValidParentEmail, normalizeParentEmail } from "@/app/lib/eleves-parent-emails";
import { drizzleEleveActifPourListes } from "@/app/lib/eleve-actif-scope";
import {
  foyerFratrieSiblingsSort,
  isFoyerDoublonCouvert,
  type DoublonFoyer,
  type FratrieSibling,
} from "@/app/lib/foyer-fratrie-format";

export type { FratrieSibling } from "@/app/lib/foyer-fratrie-format";

/** « Chez nous » : inscrit encore présent (pas sorti) ou préinscrit en cours d'arrivée. */
function fratrieActifScope() {
  return or(drizzleEleveActifPourListes(), eq(eleve.status, "preinscrit"));
}

function cleanEmails(emails: Array<string | null | undefined>): string[] {
  const out = new Set<string>();
  for (const raw of emails) {
    const e = normalizeParentEmail(String(raw || ""));
    if (e && isValidParentEmail(e)) out.add(e);
  }
  return [...out];
}

/**
 * Frères et sœurs d'un élève (ou d'un futur élève) :
 * - les enfants des foyers déjà liés à l'élève ;
 * - les enfants des foyers dont un responsable a l'un des e-mails donnés ;
 * - les élèves dont la fiche porte l'un de ces e-mails (parent / parent1 / parent2).
 * L'élève lui-même est exclu ; seuls les inscrits et préinscrits sont retenus.
 * Lecture seule, réservée au personnel (agenda direction, dossier élève).
 */
export async function listFratrieSiblings(opts: {
  etablissementId: string;
  eleveId?: string | null;
  parentEmails: Array<string | null | undefined>;
}): Promise<FratrieSibling[]> {
  const db = getDb();
  const etabId = opts.etablissementId;
  const selfId = opts.eleveId?.trim() || null;
  const emails = cleanEmails(opts.parentEmails);

  const foyerIds = new Set<string>();
  if (selfId) {
    const links = await db
      .select({ foyerId: eleveFoyerLink.foyerId })
      .from(eleveFoyerLink)
      .where(and(eq(eleveFoyerLink.etablissementId, etabId), eq(eleveFoyerLink.eleveId, selfId)));
    for (const l of links) foyerIds.add(l.foyerId);
  }
  if (emails.length) {
    const rows = await db
      .selectDistinct({ foyerId: foyerResponsable.foyerId })
      .from(foyerResponsable)
      .where(
        and(
          eq(foyerResponsable.etablissementId, etabId),
          inArray(sql<string>`lower(trim(coalesce(${foyerResponsable.email}, '')))`, emails),
        ),
      );
    for (const r of rows) foyerIds.add(r.foyerId);
  }

  const byId = new Map<string, FratrieSibling>();

  if (foyerIds.size) {
    const kids = await db
      .select({
        id: eleve.id,
        nom: eleve.nom,
        prenom: eleve.prenom,
        classe: eleve.classe,
        status: eleve.status,
      })
      .from(eleveFoyerLink)
      .innerJoin(eleve, eq(eleve.id, eleveFoyerLink.eleveId))
      .where(
        and(
          eq(eleveFoyerLink.etablissementId, etabId),
          eq(eleve.etablissementId, etabId),
          inArray(eleveFoyerLink.foyerId, [...foyerIds]),
          fratrieActifScope(),
          selfId ? ne(eleve.id, selfId) : undefined,
        ),
      );
    for (const k of kids) byId.set(k.id, k);
  }

  if (emails.length) {
    const lower = (col: typeof eleve.parentEmail | typeof eleve.parent1Email | typeof eleve.parent2Email) =>
      sql<string>`lower(trim(coalesce(${col}, '')))`;
    const ficheMatches = await db
      .select({
        id: eleve.id,
        nom: eleve.nom,
        prenom: eleve.prenom,
        classe: eleve.classe,
        status: eleve.status,
      })
      .from(eleve)
      .where(
        and(
          eq(eleve.etablissementId, etabId),
          fratrieActifScope(),
          selfId ? ne(eleve.id, selfId) : undefined,
          or(
            inArray(lower(eleve.parentEmail), emails),
            inArray(lower(eleve.parent1Email), emails),
            inArray(lower(eleve.parent2Email), emails),
          ),
        ),
      );
    for (const k of ficheMatches) if (!byId.has(k.id)) byId.set(k.id, k);
  }

  return foyerFratrieSiblingsSort([...byId.values()]);
}

export type FoyerRattachementSuggestion = {
  foyerId: string;
  label: string;
  /** E-mail commun qui a permis le rapprochement. */
  matchedEmails: string[];
  responsables: Array<{
    prenom: string;
    nom: string;
    email: string | null;
    telephone: string | null;
    emailEnCommun: boolean;
  }>;
  enfants: Array<{ id: string; prenom: string; nom: string; classe: string | null; status: string }>;
};

/** E-mails « de la famille » d'un élève : fiche + responsables des foyers déjà liés. */
async function emailsForEleve(etabId: string, eleveId: string): Promise<{
  emails: string[];
  linkedFoyerIds: string[];
} | null> {
  const db = getDb();
  const [row] = await db
    .select({
      parentEmail: eleve.parentEmail,
      parent1Email: eleve.parent1Email,
      parent2Email: eleve.parent2Email,
    })
    .from(eleve)
    .where(and(eq(eleve.etablissementId, etabId), eq(eleve.id, eleveId)))
    .limit(1);
  if (!row) return null;
  const links = await db
    .select({ foyerId: eleveFoyerLink.foyerId })
    .from(eleveFoyerLink)
    .where(and(eq(eleveFoyerLink.etablissementId, etabId), eq(eleveFoyerLink.eleveId, eleveId)));
  const linkedFoyerIds = links.map((l) => l.foyerId);
  const raw: Array<string | null> = [row.parentEmail, row.parent1Email, row.parent2Email];
  if (linkedFoyerIds.length) {
    const resps = await db
      .select({ email: foyerResponsable.email })
      .from(foyerResponsable)
      .where(
        and(
          eq(foyerResponsable.etablissementId, etabId),
          inArray(foyerResponsable.foyerId, linkedFoyerIds),
        ),
      );
    for (const r of resps) raw.push(r.email);
  }
  return { emails: cleanEmails(raw), linkedFoyerIds };
}

/**
 * Foyers existants (non liés à l'élève) dont un responsable partage un e-mail
 * avec la famille de l'élève. Sert à proposer un rattachement : jamais automatique,
 * car rattacher donne aux adultes du foyer l'accès à l'enfant (familles recomposées).
 */
export async function listFoyerRattachementSuggestions(opts: {
  etablissementId: string;
  eleveId: string;
}): Promise<FoyerRattachementSuggestion[]> {
  const base = await emailsForEleve(opts.etablissementId, opts.eleveId);
  if (!base || !base.emails.length) return [];
  return describeFoyersByEmails(opts.etablissementId, base.emails, base.linkedFoyerIds);
}

/**
 * Familles déjà connues pour des e-mails saisis (formulaire « Créer un dossier »).
 * Personnel autorisé seulement (lecture).
 */
export async function findFoyersByParentEmails(opts: {
  etablissementId: string;
  emails: Array<string | null | undefined>;
}): Promise<FoyerRattachementSuggestion[]> {
  const emails = cleanEmails(opts.emails).slice(0, 4);
  if (!emails.length) return [];
  return describeFoyersByEmails(opts.etablissementId, emails, []);
}

async function describeFoyersByEmails(
  etabId: string,
  emails: string[],
  excludeFoyerIds: string[],
): Promise<FoyerRattachementSuggestion[]> {
  const db = getDb();
  const emailExpr = sql<string>`lower(trim(coalesce(${foyerResponsable.email}, '')))`;
  const matches = await db
    .select({ foyerId: foyerResponsable.foyerId, email: emailExpr })
    .from(foyerResponsable)
    .where(and(eq(foyerResponsable.etablissementId, etabId), inArray(emailExpr, emails)));
  const excluded = new Set(excludeFoyerIds);
  const emailsByFoyer = new Map<string, Set<string>>();
  for (const m of matches) {
    if (excluded.has(m.foyerId)) continue;
    const s = emailsByFoyer.get(m.foyerId) ?? new Set<string>();
    s.add(m.email);
    emailsByFoyer.set(m.foyerId, s);
  }
  const foyerIds = [...emailsByFoyer.keys()].sort().slice(0, 10);
  if (!foyerIds.length) return [];

  const [foyers, resps, kids] = await Promise.all([
    db
      .select({ id: foyer.id, label: foyer.label })
      .from(foyer)
      .where(and(eq(foyer.etablissementId, etabId), inArray(foyer.id, foyerIds))),
    db
      .select({
        foyerId: foyerResponsable.foyerId,
        prenom: foyerResponsable.prenom,
        nom: foyerResponsable.nom,
        email: foyerResponsable.email,
        telephone: foyerResponsable.telephone,
      })
      .from(foyerResponsable)
      .where(and(eq(foyerResponsable.etablissementId, etabId), inArray(foyerResponsable.foyerId, foyerIds)))
      .orderBy(asc(foyerResponsable.rang)),
    db
      .select({
        foyerId: eleveFoyerLink.foyerId,
        id: eleve.id,
        prenom: eleve.prenom,
        nom: eleve.nom,
        classe: eleve.classe,
        status: eleve.status,
      })
      .from(eleveFoyerLink)
      .innerJoin(eleve, eq(eleve.id, eleveFoyerLink.eleveId))
      .where(
        and(
          eq(eleveFoyerLink.etablissementId, etabId),
          eq(eleve.etablissementId, etabId),
          inArray(eleveFoyerLink.foyerId, foyerIds),
        ),
      )
      .orderBy(asc(eleve.nom), asc(eleve.prenom)),
  ]);

  return foyers.map((f) => ({
    foyerId: f.id,
    label: f.label,
    matchedEmails: [...(emailsByFoyer.get(f.id) ?? [])].sort(),
    responsables: resps
      .filter((r) => r.foyerId === f.id)
      .map((r) => {
        const email = normalizeParentEmail(String(r.email || "")) || null;
        return {
          prenom: r.prenom,
          nom: r.nom,
          email,
          telephone: r.telephone?.trim() || null,
          emailEnCommun: Boolean(email && emails.includes(email)),
        };
      }),
    enfants: kids
      .filter((k) => k.foyerId === f.id)
      .map(({ foyerId: _f, ...k }) => k),
  }));
}

/**
 * À la création d'un dossier : rattacher le nouvel élève à un foyer choisi par le personnel.
 * Le foyer doit partager un e-mail avec les parents saisis (contrôle serveur).
 */
export async function foyerMatchesParentEmails(opts: {
  etablissementId: string;
  foyerId: string;
  emails: Array<string | null | undefined>;
}): Promise<boolean> {
  const emails = cleanEmails(opts.emails);
  if (!emails.length) return false;
  const db = getDb();
  const rows = await db
    .select({ x: sql`1` })
    .from(foyerResponsable)
    .where(
      and(
        eq(foyerResponsable.etablissementId, opts.etablissementId),
        eq(foyerResponsable.foyerId, opts.foyerId),
        inArray(sql<string>`lower(trim(coalesce(${foyerResponsable.email}, '')))`, emails),
      ),
    )
    .limit(1);
  return rows.length > 0;
}

type ReadDb = Pick<ReturnType<typeof getDb>, "select">;

/** Le foyer a-t-il des données propres (facturation, SEPA, messagerie) ? */
async function foyerHasAttachedData(db: ReadDb, etabId: string, foyerId: string): Promise<boolean> {
  const checks = await Promise.all([
    db.select({ x: sql`1` }).from(foyerFacturation)
      .where(and(eq(foyerFacturation.etablissementId, etabId), eq(foyerFacturation.foyerId, foyerId))).limit(1),
    db.select({ x: sql`1` }).from(facture)
      .where(and(eq(facture.etablissementId, etabId), eq(facture.foyerId, foyerId))).limit(1),
    db.select({ x: sql`1` }).from(encaissement)
      .where(and(eq(encaissement.etablissementId, etabId), eq(encaissement.foyerId, foyerId))).limit(1),
    db.select({ x: sql`1` }).from(familleThread)
      .where(and(eq(familleThread.etablissementId, etabId), eq(familleThread.foyerId, foyerId))).limit(1),
    db.select({ x: sql`1` }).from(familleNotif)
      .where(and(eq(familleNotif.etablissementId, etabId), eq(familleNotif.foyerId, foyerId))).limit(1),
  ]);
  return checks.some((rows) => rows.length > 0);
}

async function loadFoyerForDoublon(db: ReadDb, etabId: string, foyerId: string): Promise<DoublonFoyer | null> {
  const [f] = await db
    .select({ adresse: foyer.adresse, codePostal: foyer.codePostal, ville: foyer.ville })
    .from(foyer)
    .where(and(eq(foyer.etablissementId, etabId), eq(foyer.id, foyerId)))
    .limit(1);
  if (!f) return null;
  const [kids] = await db
    .select({ n: sql<number>`count(*)::int` })
    .from(eleveFoyerLink)
    .where(and(eq(eleveFoyerLink.etablissementId, etabId), eq(eleveFoyerLink.foyerId, foyerId)));
  const responsables = await db
    .select({
      email: foyerResponsable.email,
      telephone: foyerResponsable.telephone,
      userId: foyerResponsable.userId,
      autoriteParentale: foyerResponsable.autoriteParentale,
      contactUrgence: foyerResponsable.contactUrgence,
      peutRecuperer: foyerResponsable.peutRecuperer,
      payeur: foyerResponsable.payeur,
    })
    .from(foyerResponsable)
    .where(and(eq(foyerResponsable.etablissementId, etabId), eq(foyerResponsable.foyerId, foyerId)));
  return {
    nbEnfants: kids?.n ?? 0,
    adresse: [f.adresse, f.codePostal, f.ville].map((v) => (v || "").trim()).filter(Boolean).join(" "),
    hasAttachedData: await foyerHasAttachedData(db, etabId, foyerId),
    responsables,
  };
}

/**
 * Rattache l'élève à un foyer proposé (contrôle : le foyer doit faire partie
 * des suggestions, donc partager un e-mail). L'ancien foyer de l'élève n'est
 * délié que s'il est un vrai doublon de préinscription (voir isFoyerDoublonCouvert) :
 * rien ne s'y perd. Le foyer lui-même n'est jamais supprimé. Les contrôles sont
 * refaits dans la transaction, sous verrou des liens.
 */
export async function rattacherEleveAuFoyer(opts: {
  etablissementId: string;
  eleveId: string;
  foyerId: string;
}): Promise<
  | { ok: true; doublonRetireFoyerIds: string[]; ancienFoyerConserve: boolean }
  | { ok: false; status: number; error: string }
> {
  const etabId = opts.etablissementId;
  const suggestions = await listFoyerRattachementSuggestions({
    etablissementId: etabId,
    eleveId: opts.eleveId,
  });
  if (!suggestions.some((s) => s.foyerId === opts.foyerId)) {
    return { ok: false, status: 400, error: "Ce foyer ne correspond plus aux e-mails de l'élève." };
  }
  const db = getDb();

  return db.transaction(async (tx) => {
    // Verrou : les liens de l'élève et ceux des foyers concernés.
    const linked = await tx
      .select({ foyerId: eleveFoyerLink.foyerId })
      .from(eleveFoyerLink)
      .where(and(eq(eleveFoyerLink.etablissementId, etabId), eq(eleveFoyerLink.eleveId, opts.eleveId)))
      .for("update");
    const oldIds = linked.map((l) => l.foyerId).filter((id) => id !== opts.foyerId);

    const target = await loadFoyerForDoublon(tx, etabId, opts.foyerId);
    if (!target) return { ok: false as const, status: 404, error: "Foyer introuvable." };

    const doublons: string[] = [];
    for (const fid of oldIds) {
      await tx
        .select({ x: sql`1` })
        .from(eleveFoyerLink)
        .where(and(eq(eleveFoyerLink.etablissementId, etabId), eq(eleveFoyerLink.foyerId, fid)))
        .for("update");
      const old = await loadFoyerForDoublon(tx, etabId, fid);
      if (old && isFoyerDoublonCouvert(old, target.responsables)) doublons.push(fid);
    }

    await tx
      .insert(eleveFoyerLink)
      .values({ etablissementId: etabId, eleveId: opts.eleveId, foyerId: opts.foyerId, relation: "principal" })
      .onConflictDoNothing();
    if (doublons.length) {
      await tx
        .delete(eleveFoyerLink)
        .where(
          and(
            eq(eleveFoyerLink.etablissementId, etabId),
            eq(eleveFoyerLink.eleveId, opts.eleveId),
            inArray(eleveFoyerLink.foyerId, doublons),
          ),
        );
    }
    return {
      ok: true as const,
      doublonRetireFoyerIds: doublons,
      ancienFoyerConserve: oldIds.length > doublons.length,
    };
  });
}
