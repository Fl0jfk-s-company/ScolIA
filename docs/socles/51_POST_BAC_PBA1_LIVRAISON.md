# Socle 51, lots PBA0 et PBA1 : statut d'apprenant daté (livraison)

**Date :** 2026-12-08. **Branche :** `claude/project-thread-ogx09k`. **Statut :** serveur implémenté et testé en local (labo PostgreSQL 16) ; pas d'écran, pas de route HTTP (comme les lots RH du socle 49), **pas prêt pilote**.
**Conception de référence :** `51_POST_BAC_APPRENTISSAGE.md` (§7, §20.1, §25, §26 ; R-PBA2, R-PBA3 ; PBD-01, PBD-02, PBD-04).
**Migrations :** **3020** (périodes et journal) et **3021** (colonne annuelle réduite à une projection, garde PBA0), en fin de `MIGRATIONS` (règle 38) ; `MIGRATION_TAG` inchangé. Plage 3020–3039 vérifiée libre sur toutes les branches distantes le 2026-12-08.

## Ce qui est livré

| Besoin | Livré |
|---|---|
| PBA-102 ouvrir une période | `statut_ouvrir` : première période d'un élève, rattachée à la scolarisation qui couvre la date. |
| PBA-103 changer de statut à une date | `statut_changer` : ferme la période en cours à la date d'effet (jamais avant son début), ouvre la suivante ; l'historique antérieur n'est pas touché. Date passée admise (contrat signé le 15 novembre, saisi le 20), date future admise (changement à venir). |
| Annulation d'un changement à venir | `statut_annuler_a_venir` : seul le dernier statut, seulement s'il n'a pas pris effet ; la période précédente est rouverte. Un statut en vigueur ne s'annule jamais. |
| PBA-104 historique | `statut_historique` (`eleves.lire` sur l'élève, élève protégé invisible) ; `statut_apprenant_a(jour)` pour que les autres domaines déduisent leurs règles du statut à la date du fait (R-PBA3). |
| PBA-105 reprise | `statut_proposer_reprise` (une proposition par élève sans période) et `statut_appliquer_reprise` : « autre » n'est jamais converti seul (choix et motif exigés) ; un autre statut que la colonne est refusé en reprise. |
| Six statuts (PBD-02) | `scolaire`, `etudiant`, `apprenti`, `apprenti_sans_contrat`, `stagiaire_formation_continue`, `autre` (enum `StatutApprenant` et contrainte de `ent_eleve_inscription`). |
| PBA0 / PBD-01 | La colonne annuelle est une **projection** des périodes. Réécrite à la main sur une année commencée, elle est refusée si des absences existent sur l'année ou si l'élève a des périodes datées (garde en base, trigger 3021, et donc pour tout appelant). Année pas commencée : correction libre. |
| PBD-04 | Déjà corrigé sur ENT (`cellule_csv` neutralise les formules dans l'export Parcoursup) : rien à faire. |

## Garanties de la base

Exclusion gist (aucun chevauchement par élève), une seule période ouverte, période immuable (seule sa fermeture), suppression refusée sauf période à venir, journal `ent_eleve_statut_journal` en ajout seul (UPDATE, DELETE et TRUNCATE refusés), RLS d'établissement forcée, `search_path` fixé sur les fonctions. Registre des données : deux tables « dossier_eleve », données personnelles ; périodes exportées en portabilité.

## Tests

`tests_postbac_pba1.rs` (labo) : ouverture, changement daté et historique intact, projection, refus (même statut, date antérieure, source inconnue, pièce sans source), protections de la base (chevauchement, réécriture, suppression, journal), droits (parent refusé) ; changement à venir annulable et statut en vigueur non annulable ; réécriture refusée d'une année commencée avec faits, libre sans fait, refusée avec périodes ; reprise (« autre » jamais converti seul). Compte RLS de `tests_rls.rs` : +2.

## Hors du lot (à reprendre)

1. **Routes HTTP et écrans** (historique, changement de statut, reprise) : lot suivant côté API et Leptos.
2. **Événements** `eleve.statut_ouvert|change` : non émis (leur consommation par assiduité, avis et facturation vient avec PBA5 et PBA6) ; le journal tient lieu de trace.
3. **`PUT /eleves/{id}/inscriptions/{annee_id}` sans `statut_apprenant`** : la route le remplace par « scolaire » ; sur une année commencée avec faits, un élève non « scolaire » verra donc sa mise à jour refusée jusqu'à ce que la route conserve la valeur existante.
4. **Faits** : seules les absences (`ent_absence`) comptent pour PBA0 ; les notes et la discipline sont à ajouter quand les domaines liront le statut.
5. Retrait de la colonne annuelle (lot PBA14, sur décision).

## Suite (26 décembre 2026) : événements et PBA-271
* `eleve.statut_ouvert`, `eleve.statut_change`, `eleve.statut_annule` écrits dans la transaction (identifiants et codes seulement) ; aucun consommateur encore.
* PBA-271 : changement de statut en masse (groupe ou élèves choisis, 500 au plus) : aperçu puis confirmation avec empreinte, une seule transaction ; web `/web/postbac/statut`. Aucune migration.
