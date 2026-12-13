import "server-only";

import { and, eq, inArray } from "drizzle-orm";
import { getDb, isDatabaseConfigured } from "@/db/index";
import { user } from "@/db/schema";
import { getJson, putJson } from "@/app/lib/s3-storage";
import { listStaffMembersLite } from "@/app/lib/members-db";
import { listAvatarVersions } from "@/app/lib/avatar-db";
import { avatarUrl } from "@/app/lib/avatar-rules";
import { nettoyerAnnuaire, type AnnuaireEntree, type CompteAnnuaire } from "@/app/lib/annuaire-appel";

/** Annuaire de l'établissement courant (Paramètres → Annuaire téléphonique). */
const CLE = "settings/annuaire-telephones.json";

export async function chargerAnnuaire(): Promise<AnnuaireEntree[]> {
  const hit = await getJson<unknown>(CLE);
  return hit ? nettoyerAnnuaire(hit.data) : [];
}

export async function enregistrerAnnuaire(entrees: unknown): Promise<AnnuaireEntree[]> {
  const propre = nettoyerAnnuaire(entrees);
  await putJson(CLE, { version: 2, entrees: propre, updatedAt: new Date().toISOString() });
  return propre;
}

/** Comptes du personnel de l'établissement (sans parents ni élèves), pour le rapprochement. */
export async function listerComptesPersonnel(etablissementId: string): Promise<CompteAnnuaire[]> {
  const membres = await listStaffMembersLite(etablissementId);
  return membres
    .filter((m) => m.userId)
    .map((m) => {
      const [prenomNom, ...reste] = (m.displayName ?? "").trim().split(/\s+/);
      return {
        id: m.userId!,
        prenom: (m.firstName ?? prenomNom ?? "").trim(),
        nom: (m.lastName ?? reste.join(" ")).trim(),
        email: (m.email ?? "").trim().toLowerCase(),
      };
    })
    .sort((a, b) => `${a.nom} ${a.prenom}`.localeCompare(`${b.nom} ${b.prenom}`, "fr"));
}

/**
 * E-mail et photo des comptes liés, limités à l'établissement (un id d'un autre
 * établissement est ignoré).
 */
export async function infosComptesLies(
  etablissementId: string,
  ids: string[],
): Promise<Map<string, { email: string; photo: string | null }>> {
  const uniques = [...new Set(ids.filter(Boolean))];
  if (!uniques.length || !isDatabaseConfigured()) return new Map();
  const rows = await getDb()
    .select({ id: user.id, email: user.email })
    .from(user)
    .where(and(eq(user.etablissementId, etablissementId), inArray(user.id, uniques)));
  const photos = await listAvatarVersions(rows.map((r) => r.id)).catch(() => new Map<string, Date>());
  return new Map(
    rows.map((r) => {
      const v = photos.get(r.id);
      return [r.id, { email: (r.email ?? "").toLowerCase(), photo: v ? avatarUrl(r.id, v) : null }];
    }),
  );
}
