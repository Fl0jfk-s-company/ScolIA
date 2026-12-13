/** Règle d'accès seule (sans l'annuaire) : importable côté navigateur. */

/**
 * Qui voit l'annuaire : tout le personnel de l'établissement sauf les professeurs
 * (un professeur qui a aussi un autre rôle interne, ex. CPE, le voit).
 */
const ROLES_ANNUAIRE = new Set([
  "admin",
  "master",
  "administratif",
  "accueil",
  "direction",
  "direction_ecole",
  "direction_college",
  "direction_lycee",
  "comptabilite",
  "maintenance",
  "infirmerie",
  "psychologue",
  "surveillant",
  "internat",
  "cpe",
]);

export function peutUtiliserAnnuaireAppel(roles: readonly string[]): boolean {
  return roles.some((r) => ROLES_ANNUAIRE.has(r));
}
