import "server-only";

/**
 * Partenariats — ajout direct d’élèves de l’établissement à une offre (coupon papier,
 * liste déjà connue…), sans passer par le coupon en ligne. Lecture des fiches élèves
 * et des responsables bornée à l’établissement courant.
 */
import { and, asc, desc, eq, inArray, ne } from "drizzle-orm";
import { getDb } from "@/db/index";
import { eleve, eleveFoyerLink, foyerResponsable, partenariatInscription } from "@/db/schema";
import { drizzleEleveActifPourListes } from "@/app/lib/eleve-actif-scope";
import { sqlPersonNameMatches } from "@/app/lib/person-name-search";
import { niveauScolaireLabel } from "@/app/lib/pilotage-eleves-logic";
import { mapInscription } from "@/app/lib/partenariats-db";
import type { PartenariatInscriptionRecord } from "@/app/lib/partenariats-types";

export type PartenariatEleveCandidat = {
  id: string;
  nom: string;
  prenom: string;
  classe: string;
  dejaInscrit: boolean;
};

export const nameKey = (prenom: string, nom: string) =>
  `${prenom}§${nom}`
    .normalize("NFD")
    .replace(/[̀-ͯ]/g, "")
    .toLowerCase()
    .replace(/\s+/g, " ")
    .trim();

async function inscritsKeys(etabId: string, offreId: string): Promise<Set<string>> {
  const rows = await getDb()
    .select({ p: partenariatInscription.eleveFirstName, n: partenariatInscription.eleveLastName })
    .from(partenariatInscription)
    .where(
      and(
        eq(partenariatInscription.etablissementId, etabId),
        eq(partenariatInscription.offreId, offreId),
        ne(partenariatInscription.status, "annulee"),
      ),
    );
  return new Set(rows.map((r) => nameKey(r.p, r.n)));
}

/** Recherche d’élèves actifs de l’établissement (nom, prénom ou classe). */
export async function searchElevesPourOffre(
  etabId: string,
  offreId: string,
  q: string,
): Promise<PartenariatEleveCandidat[]> {
  const needle = q.trim();
  if (needle.length < 2) return [];
  const [rows, keys] = await Promise.all([
    getDb()
      .select({ id: eleve.id, nom: eleve.nom, prenom: eleve.prenom, classe: eleve.classe })
      .from(eleve)
      .where(
        and(
          eq(eleve.etablissementId, etabId),
          drizzleEleveActifPourListes()!,
          sqlPersonNameMatches({ nom: eleve.nom, prenom: eleve.prenom, extras: [eleve.classe], query: needle }),
        ),
      )
      .orderBy(asc(eleve.classe), asc(eleve.nom), asc(eleve.prenom))
      // Assez pour une classe entière (« 3e B »).
      .limit(60),
    inscritsKeys(etabId, offreId),
  ]);
  return rows.map((r) => ({
    id: r.id,
    nom: r.nom,
    prenom: r.prenom,
    classe: r.classe || "",
    dejaInscrit: keys.has(nameKey(r.prenom, r.nom)),
  }));
}

/**
 * Inscrit directement des élèves de l’établissement, au statut « validée ».
 * Parent = premier responsable du foyer (autorité parentale d’abord, puis rang),
 * à défaut les coordonnées parent de la fiche élève. Les élèves déjà inscrits sont ignorés.
 */
export async function addElevesToOffre(
  etabId: string,
  offreId: string,
  eleveIds: string[],
): Promise<{ added: PartenariatInscriptionRecord[]; skipped: string[] }> {
  const ids = [...new Set(eleveIds)].slice(0, 200);
  if (ids.length === 0) return { added: [], skipped: [] };
  const db = getDb();

  const eleves = await db
    .select({
      id: eleve.id,
      nom: eleve.nom,
      prenom: eleve.prenom,
      classe: eleve.classe,
      dateNaissance: eleve.dateNaissance,
      parentEmail: eleve.parentEmail,
      parent1Email: eleve.parent1Email,
      parent2Email: eleve.parent2Email,
      parentPhone: eleve.parentPhone,
      parent1Phone: eleve.parent1Phone,
    })
    .from(eleve)
    .where(and(eq(eleve.etablissementId, etabId), inArray(eleve.id, ids)));

  const resp = await db
    .select({
      eleveId: eleveFoyerLink.eleveId,
      nom: foyerResponsable.nom,
      prenom: foyerResponsable.prenom,
      email: foyerResponsable.email,
      telephone: foyerResponsable.telephone,
    })
    .from(eleveFoyerLink)
    .innerJoin(
      foyerResponsable,
      and(eq(foyerResponsable.foyerId, eleveFoyerLink.foyerId), eq(foyerResponsable.etablissementId, etabId)),
    )
    .where(and(eq(eleveFoyerLink.etablissementId, etabId), inArray(eleveFoyerLink.eleveId, ids)))
    .orderBy(desc(foyerResponsable.autoriteParentale), asc(foyerResponsable.rang));
  const firstResp = new Map<string, (typeof resp)[number]>();
  for (const r of resp) {
    const cur = firstResp.get(r.eleveId);
    // Le premier responsable avec un e-mail l’emporte ; sinon le premier tout court.
    if (!cur || (!cur.email?.trim() && r.email?.trim())) firstResp.set(r.eleveId, r);
  }

  const keys = await inscritsKeys(etabId, offreId);
  const added: PartenariatInscriptionRecord[] = [];
  const skipped: string[] = [];
  const now = new Date();
  for (const e of eleves) {
    const label = `${e.prenom} ${e.nom}`.trim();
    const k = nameKey(e.prenom, e.nom);
    if (keys.has(k)) {
      skipped.push(label);
      continue;
    }
    const r = firstResp.get(e.id);
    const email = (r?.email || e.parent1Email || e.parentEmail || e.parent2Email || "").trim().toLowerCase();
    const phone = (r?.telephone || e.parent1Phone || e.parentPhone || "").trim();
    const classe = (e.classe || "").trim();
    const [row] = await db
      .insert(partenariatInscription)
      .values({
        etablissementId: etabId,
        offreId,
        eleveId: e.id,
        eleveFirstName: e.prenom.trim().slice(0, 80),
        eleveLastName: e.nom.trim().slice(0, 80),
        eleveNiveau: (niveauScolaireLabel(classe) || "").slice(0, 40),
        eleveClasse: classe.slice(0, 40),
        eleveBirthDate: e.dateNaissance ? String(e.dateNaissance).slice(0, 10) : null,
        parentFirstName: (r?.prenom || "").trim().slice(0, 80),
        parentLastName: (r?.nom || (r ? "" : e.nom) || "").trim().slice(0, 80),
        parentEmail: email.slice(0, 200),
        parentPhone: phone.slice(0, 40),
        engagementAcceptedAt: now,
        status: "validee",
        adminNote: "Ajouté par l’établissement depuis la liste des élèves.",
        updatedAt: now,
      })
      .returning();
    keys.add(k);
    added.push(mapInscription(row));
  }
  return { added, skipped };
}
