## Mise à jour du 2026-12-13 (socle 18, lot FO8)

- **2371** `acc_campagne_renouvellement` : table `ent_acc_campagne` (une campagne de renouvellement de rentrée par établissement et par année, close une seule fois). Prise dans la réserve 2371–2377 du socle 18 ; ajoutée **en fin de tableau** de `migrate.rs` (règle 38), sous 6429 : `MIGRATION_TAG` inchangé.

## Mise à jour du 2026-12-13 (socle 18, lots FO4 et FO6, branche `claude/lot-base-nbh0h1`)
**2368** `frm_anonymes_resultats` : confidentialité `anonyme` (contrainte remplacée), colonnes `texte_libre_anonyme`, `resultats_publies_le`, `resultats_publies_par` sur `ent_frm_formulaire`, garde de verrouillage, nouveaux actes de journal ; tables `ent_frm_participation` (jour seulement), `ent_frm_soumission_anonyme`, `ent_frm_valeur_anonyme` (sans aucune clé vers la participation), `ent_frm_export` (journal en ajout seul) ; RLS posée (+4 tables). Appliquée juste après 2366 ; numéro sous 3808, `MIGRATION_TAG` inchangé. **2369–2379 restent libres** (FO5 : usages déclarés ; FO8 ; FO13 : RLS stricte et retraits en 2378–2379).


