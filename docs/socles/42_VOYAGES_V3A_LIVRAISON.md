# Socle 42 « Sorties et voyages » — lot V3a « appel de départ et retour » : livraison

Branche `claude/voyages-v3a` (empilée sur V10a, elle-même sur V7a). Conception : `docs/socles/42_SORTIES_VOYAGES.md` §15.2, VOY-128, VOY-202, VOY-129, VOY-207, R-SV24, R-SV31.

**Statut : implémenté ; compilation vérifiée en local, tests de base exécutés par la CI uniquement** ; non validé par Florian, non prêt pilote.

## 1. Livré

- **Appel de départ** (`POST /voyages/{id}/appel-depart`, corps `{presents: [participant_id]}`) : sortie `prete` → `en_cours` ; participant `pret` présent → `parti`, non présent → `absent_depart` (le cœur le voit absent de ses séances) ; un présent non `pret` (inscrit, bloqué) **n'est pas embarqué** : rendu dans `non_prets_presents` pour décision du responsable ; identifiant étranger à la sortie refusé ; l'attendu de l'internat suit (`internat_resynchroniser`).
- **Retour** (`POST /voyages/{id}/retour`, corps `[{participant_id, etat, personne_id?}]`, états `rentre`, `remis`, `parti_seul_autorise`), par lots : la sortie passe `rentree` **seulement quand plus aucun participant n'est `parti` ou `rentre`** (R-SV31) ; sinon elle reste en cours et la réponse rend les `restants`. Rejouer un état déjà posé ne fait rien. **Remise** (migration 735) : `remis` désigne la personne qui reprend l'élève (`personne_id`), contrôlée par la porte unique de l'internat (`ent_internat_remise` : titulaire, personne autorisée, tiers autorisé ; interdiction prioritaire) et tracée dans `ent_sortie_remise` (ajout seul) ; la garde de base (migration 2827) est remplacée : l'état ne s'écrit que si la trace existe dans la même transaction.
- **Trace** : `ent_sortie_appel` (migration 732, ajout seul, RLS) : un appel de départ et un constat de retour par sortie, avec nombres et auteur, sans nom ; faits par participant dans `ent_sortie_participant_fait` ; journal de la sortie `appel_depart`, `retour_constate`.
- **Droits** : porteur, encadrant de la sortie, `voyages.valider` ou `voyages.participants`. « Parti seul autorisé » exige `voyages.valider`.

- **Trousses (VOY-191, V4)** : les trousses des élèves **présents** non cochées « emportée » (socle 34 S7) **bloquent** l'appel de départ ; le message ne porte qu'un rappel, la confirmation explicite (`trousses_absentes_confirmees`) laisse partir et laisse une trace au journal avec le nombre. Le décompte vit dans `sante_s7.rs` : le service des voyages n'ouvre aucune table de santé (R-S42).

## 2. Limites assumées

Le contrôle de l'**autorisation** de départ seul relève du socle 14 (non branché) : le droit de validation en tient lieu. Aucun avis n'est envoyé (ni famille, R-SV3, ni vie scolaire : à brancher avec V5). Appel hors ligne, appels d'étape, neutralisation de l'emploi du temps, non-partants : lots V3 suivants et V6.

## 3. Compteurs

`Action::TOUTES` inchangé. Tables avec RLS : base ENT **+ 1** (`ent_sortie_appel`). `MIGRATION_TAG` inchangé (732 < 6429). Migration 732 en fin de tableau (règle 38), additive.

## 4. Tests

`tests_voyages_v3a.rs` : départ (partis, absents, identifiant étranger, parent refusé, second appel refusé), retour partiel puis complet (parti seul exige la direction, état inconnu refusé, ajout seul, retour après la fin refusé), absent au départ non remis, présent bloqué non embarqué.
