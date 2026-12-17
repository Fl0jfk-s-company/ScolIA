# Socle 36 (suivi social), lot SO1 — niveaux, cercles, cellule protection, journal : livraison

**Date :** 2026-12-13. **Branche :** `claude/project-thread-2qenw1-so36`, sur ENT, avec SO0 (PR 542, qui remplace la 330). **Migration :** **2721**, en fin de `migrate.rs` (règle 38). Serveur seulement, pas prêt pilote. **Conception :** `36_SUIVI_SOCIAL.md` §5, §6, §16, §17, §22 ; R-SOC1, R-SOC3, R-SOC17, R-SOC25, R-SOC28.

## Livré
* **Niveaux** : N-0 toujours actif ; N-1 exige l'attestation écrite du DPO (objet du coffre, droit `suivi.niveau.attester`, distinct de celui qui active) ; N-2 exige en plus la référence de l'hébergement HDS et N-1 actif ; N-1 ne se désactive pas sous N-2. Les règles sont aussi des contraintes de base ; chaque changement laisse une ligne en ajout seul.
* **Cercles** : protection, psy, social, veille, commission ; une appartenance se clôt, ne se supprime pas ; une appartenance active par agent et par cercle. **La direction ne s'inscrit pas aux cercles psy et social.** Les rôles admis dépendent du cercle.
* **Cellule protection** : au plus quatre membres actifs, **jamais vidée** (déclencheur avec verrou, donc sûr en accès concurrents). **Empêchement** (CSOC-02) : refusé si plus personne ne resterait en mesure de décider ; `suivi_cellule_decideurs` rend les membres actifs sans empêchement du jour (pour SO2).
* **Paramètres** : CRIP (canal et adresse vont ensemble), parquet, délais ; **adultes de confiance**.
* **Journal des accès** `ent_sui_acces` : ajout seul, sans contenu ; chaque lecture ou écriture des cercles, niveaux et paramètres écrit sa trace **dans la même transaction** (si la trace échoue, l'opération échoue). Lecture réservée au titulaire actif du cercle ou au DPO, jamais par un droit générique ; la lecture du journal est elle-même tracée.
* **Droits** (sans rôle par défaut) : `suivi.niveau.lire|gerer|attester`, `suivi.parametrer`, `suivi.cellule_protection.gerer`, `suivi.cercles.gerer`, `suivi.journal.lire`. Routes `/suivi/...` (sans cache), aucun contrôle de rôle dans la couche HTTP.

## Vérifié, non vérifié
Vérifié : clippy `-D warnings` (ent-db, ent-api), tests `migrat` (10) et `registre_donnees` (15) sur PostgreSQL 16, migration rejouée deux fois, tests d'`ent-auth` (70). **Non exécuté localement** : les six scénarios labo de `tests_suivi_so1.rs` (la compilation de `ent-db --features labo` dépasse la mémoire du conteneur) ; ils tournent dans la CI de grappe.

## Hors du lot
Passkey obligatoire et sessions courtes pour la cellule (R-SOC38, couche d'authentification), alerte de lecture massive (S-2727), clés de chiffrement « protection » et « suivi » (arrivent avec les premières données chiffrées, SO2), écrans web et mobile (avec SO2), événements.
