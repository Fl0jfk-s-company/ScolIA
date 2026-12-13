import "server-only";

/**
 * Partenariats — accès d’une famille à l’inscription en ligne.
 *
 * 1. Le parent tape son e-mail ; un code à 6 chiffres part seulement si l’adresse est connue
 *    dans un foyer ou une fiche élève (inscrit ou préinscrit). Réponse toujours neutre.
 * 2. Le code vérifié ouvre une session courte (jeton aléatoire, seule son empreinte est stockée).
 * 3. La session donne les enfants liés à cet e-mail : seuls eux peuvent être inscrits.
 *
 * L’e-mail prouvé par code sert aussi de preuve pour la signature du responsable légal.
 */
import { createHash, randomBytes, randomInt, timingSafeEqual } from "node:crypto";
import { and, desc, eq, gt, gte, inArray, isNull, lt, sql } from "drizzle-orm";
import { getDb } from "@/db/index";
import {
  eleveFoyerLink,
  foyerResponsable,
  partenariatAccesFamille,
  partenariatInscription,
  preinscription,
} from "@/db/schema";
import { listChildrenForVerifiedParentEmail } from "@/app/lib/rdv-inscription-eleve";
import { isValidParentEmail, normalizeParentEmail } from "@/app/lib/eleves-parent-emails";
import { niveauScolaireLabel } from "@/app/lib/pilotage-eleves-logic";
import { nameKey } from "@/app/lib/partenariats-eleves-db";
import { niveauCodeFromLabel, niveauLabel, type PartenariatOffreRecord } from "@/app/lib/partenariats-types";

export const ACCES_CODE_TTL_MS = 15 * 60 * 1000;
export const ACCES_SESSION_TTL_MS = 2 * 60 * 60 * 1000;
export const ACCES_MAX_ATTEMPTS = 5;
const RESEND_COOLDOWN_MS = 60 * 1000;
const MAX_CODES_PER_HOUR = 5;

function hashCode(accesId: string, code: string): string {
  return createHash("sha256").update(`partenariat-acces-code:${accesId}:${code}`, "utf8").digest("hex");
}

function hashSession(secret: string): string {
  return createHash("sha256").update(`partenariat-acces-session:${secret}`, "utf8").digest("hex");
}

function safeEqualHex(a: string, b: string): boolean {
  const ba = Buffer.from(a, "hex");
  const bb = Buffer.from(b, "hex");
  return ba.length === bb.length && ba.length > 0 && timingSafeEqual(ba, bb);
}

export type AccesStartResult =
  | { kind: "sent"; code: string; email: string }
  | { kind: "unknown" }
  | { kind: "cooldown" };

/**
 * Prépare un code si l’e-mail est connu. Ne dit jamais à l’appelant public si l’adresse existe :
 * la route renvoie le même message dans tous les cas, seul l’envoi réel diffère.
 */
export async function startFamilleAcces(opts: {
  etabId: string;
  offreId: string;
  email: string;
}): Promise<AccesStartResult> {
  const email = normalizeParentEmail(opts.email);
  if (!isValidParentEmail(email)) return { kind: "unknown" };

  const children = await listChildrenForVerifiedParentEmail({
    etablissementId: opts.etabId,
    parentEmail: email,
  });

  // Verrou par (offre, e-mail) : des demandes simultanées ne contournent pas les limites.
  return getDb().transaction(async (db) => {
    await db.execute(sql`select pg_advisory_xact_lock(hashtext(${`partenariat-acces:${opts.offreId}:${email}`}))`);
    const since = new Date(Date.now() - 60 * 60 * 1000);
    const recent = await db
      .select({ createdAt: partenariatAccesFamille.createdAt })
      .from(partenariatAccesFamille)
      .where(
        and(
          eq(partenariatAccesFamille.offreId, opts.offreId),
          eq(partenariatAccesFamille.email, email),
          gte(partenariatAccesFamille.createdAt, since),
        ),
      )
      .orderBy(desc(partenariatAccesFamille.createdAt));
    if (recent.length >= MAX_CODES_PER_HOUR) return { kind: "cooldown" };
    const last = recent[0]?.createdAt?.getTime() ?? 0;
    if (Date.now() - last < RESEND_COOLDOWN_MS) return { kind: "cooldown" };
    if (children.length === 0) return { kind: "unknown" };

    const code = String(randomInt(100_000, 1_000_000));
    const [row] = await db
      .insert(partenariatAccesFamille)
      .values({
        etablissementId: opts.etabId,
        offreId: opts.offreId,
        email,
        codeHash: "pending",
        codeExpiresAt: new Date(Date.now() + ACCES_CODE_TTL_MS),
      })
      .returning({ id: partenariatAccesFamille.id });
    await db
      .update(partenariatAccesFamille)
      .set({ codeHash: hashCode(row.id, code) })
      .where(eq(partenariatAccesFamille.id, row.id));
    return { kind: "sent" as const, code, email };
  });
}

/** Vérifie le code ; renvoie le jeton de session (à garder par le navigateur) ou une erreur. */
export async function verifyFamilleAcces(opts: {
  etabId: string;
  offreId: string;
  email: string;
  code: string;
}): Promise<{ ok: true; sessionToken: string } | { ok: false; error: string }> {
  const email = normalizeParentEmail(opts.email);
  const code = String(opts.code || "").replace(/\s+/g, "");
  const invalid = { ok: false as const, error: "Code incorrect ou expiré. Demandez un nouveau code." };
  if (!isValidParentEmail(email) || !/^\d{6}$/.test(code)) return invalid;

  const db = getDb();
  const [row] = await db
    .select()
    .from(partenariatAccesFamille)
    .where(
      and(
        eq(partenariatAccesFamille.etablissementId, opts.etabId),
        eq(partenariatAccesFamille.offreId, opts.offreId),
        eq(partenariatAccesFamille.email, email),
      ),
    )
    .orderBy(desc(partenariatAccesFamille.createdAt))
    .limit(1);
  if (!row) return invalid;

  // Chaque essai consomme une tentative AVANT la comparaison, de façon atomique :
  // des requêtes simultanées ne peuvent pas dépasser la limite.
  const [counted] = await db
    .update(partenariatAccesFamille)
    .set({ attempts: sql`${partenariatAccesFamille.attempts} + 1` })
    .where(
      and(
        eq(partenariatAccesFamille.id, row.id),
        lt(partenariatAccesFamille.attempts, ACCES_MAX_ATTEMPTS),
        isNull(partenariatAccesFamille.verifiedAt),
        gt(partenariatAccesFamille.codeExpiresAt, new Date()),
      ),
    )
    .returning({ codeHash: partenariatAccesFamille.codeHash });
  if (!counted || !safeEqualHex(counted.codeHash, hashCode(row.id, code))) return invalid;

  const secret = randomBytes(32).toString("base64url");
  const now = new Date();
  const [opened] = await db
    .update(partenariatAccesFamille)
    .set({
      verifiedAt: now,
      sessionHash: hashSession(secret),
      sessionExpiresAt: new Date(now.getTime() + ACCES_SESSION_TTL_MS),
    })
    .where(and(eq(partenariatAccesFamille.id, row.id), isNull(partenariatAccesFamille.verifiedAt)))
    .returning({ id: partenariatAccesFamille.id });
  if (!opened) return invalid;
  return { ok: true, sessionToken: secret };
}

export type FamilleSession = {
  accesId: string;
  etabId: string;
  offreId: string;
  email: string;
  verifiedAt: Date;
};

export async function readFamilleSession(opts: {
  offreId: string;
  token: string | null | undefined;
}): Promise<FamilleSession | null> {
  const token = String(opts.token || "").trim();
  if (!/^[A-Za-z0-9_-]{43}$/.test(token)) return null;
  const db = getDb();
  const [row] = await db
    .select()
    .from(partenariatAccesFamille)
    .where(eq(partenariatAccesFamille.sessionHash, hashSession(token)))
    .limit(1);
  if (!row || row.offreId !== opts.offreId || !row.verifiedAt) return null;
  if (!row.sessionExpiresAt || row.sessionExpiresAt.getTime() < Date.now()) return null;
  return {
    accesId: row.id,
    etabId: row.etablissementId,
    offreId: row.offreId,
    email: row.email,
    verifiedAt: row.verifiedAt,
  };
}

export type FamilleEnfant = {
  id: string;
  prenom: string;
  nom: string;
  classe: string;
  /** Code niveau (« 3eme »…) si connu. */
  niveau: string | null;
  niveauLabel: string;
  preinscrit: boolean;
  /** Peut être inscrit à cette offre (niveau concerné, pas déjà inscrit). */
  eligible: boolean;
  raison: string | null;
};

export type FamilleVue = {
  email: string;
  parent: { prenom: string; nom: string; telephone: string };
  enfants: FamilleEnfant[];
};

/** Enfants liés à l’e-mail vérifié, avec ce qui les rend inscriptibles ou non à l’offre. */
export async function listFamilleForSession(
  session: FamilleSession,
  offre: PartenariatOffreRecord,
): Promise<FamilleVue> {
  const db = getDb();
  const children = await listChildrenForVerifiedParentEmail({
    etablissementId: session.etabId,
    parentEmail: session.email,
  });
  const ids = children.map((c) => c.id);

  const [preRows, already, responsable] = await Promise.all([
    ids.length
      ? db
          .select({ eleveId: preinscription.eleveId, niveauVise: preinscription.niveauVise })
          .from(preinscription)
          .where(and(eq(preinscription.etablissementId, session.etabId), inArray(preinscription.eleveId, ids)))
      : Promise.resolve([]),
    ids.length
      ? db
          .select({
            eleveId: partenariatInscription.eleveId,
            prenom: partenariatInscription.eleveFirstName,
            nom: partenariatInscription.eleveLastName,
          })
          .from(partenariatInscription)
          .where(
            and(
              eq(partenariatInscription.offreId, offre.id),
              inArray(partenariatInscription.status, ["soumise", "validee"]),
            ),
          )
      : Promise.resolve([]),
    findResponsableByEmail(session.etabId, session.email, ids),
  ]);
  const niveauVise = new Map(preRows.map((r) => [r.eleveId, r.niveauVise || ""]));
  // Par élève, ou par nom pour les inscriptions plus anciennes saisies sans lien vers la fiche.
  const inscrits = new Set(already.map((r) => r.eleveId).filter(Boolean));
  const inscritsNoms = new Set(already.filter((r) => !r.eleveId).map((r) => nameKey(r.prenom, r.nom)));
  const offreNiveaux = new Set(offre.niveaux);

  const enfants: FamilleEnfant[] = children.map((c) => {
    const preinscrit = c.status === "preinscrit";
    const classe = c.classe || "";
    const label =
      niveauScolaireLabel(classe) || niveauScolaireLabel(niveauVise.get(c.id) || undefined);
    const niveau = niveauCodeFromLabel(label);
    let raison: string | null = null;
    if (inscrits.has(c.id) || inscritsNoms.has(nameKey(c.prenom, c.nom))) raison = "Déjà inscrit(e)";
    else if (offreNiveaux.size > 0 && !niveau) {
      raison = "Niveau inconnu : contactez l’établissement";
    } else if (offreNiveaux.size > 0 && niveau && !offreNiveaux.has(niveau)) {
      raison = `Niveau non concerné (${niveauLabel(niveau)})`;
    }
    return {
      id: c.id,
      prenom: c.prenom,
      nom: c.nom,
      classe,
      niveau,
      niveauLabel: niveau ? niveauLabel(niveau) : label || "",
      preinscrit,
      eligible: raison === null,
      raison,
    };
  });

  // Seulement le téléphone du responsable dont c’est l’e-mail (jamais celui de l’autre parent).
  const phone = responsable?.telephone || "";
  return {
    email: session.email,
    parent: {
      prenom: responsable?.prenom || "",
      nom: responsable?.nom || "",
      telephone: phone,
    },
    enfants,
  };
}

async function findResponsableByEmail(
  etabId: string,
  email: string,
  eleveIds: string[],
): Promise<{ prenom: string; nom: string; telephone: string } | null> {
  if (!eleveIds.length) return null;
  const db = getDb();
  const rows = await db
    .select({
      prenom: foyerResponsable.prenom,
      nom: foyerResponsable.nom,
      telephone: foyerResponsable.telephone,
    })
    .from(foyerResponsable)
    .innerJoin(
      eleveFoyerLink,
      and(
        eq(eleveFoyerLink.etablissementId, foyerResponsable.etablissementId),
        eq(eleveFoyerLink.foyerId, foyerResponsable.foyerId),
      ),
    )
    .where(
      and(
        eq(foyerResponsable.etablissementId, etabId),
        inArray(eleveFoyerLink.eleveId, eleveIds),
        sql`lower(trim(coalesce(${foyerResponsable.email}, ''))) = ${email}`,
      ),
    )
    .limit(1);
  const r = rows[0];
  return r ? { prenom: r.prenom, nom: r.nom, telephone: r.telephone || "" } : null;
}
