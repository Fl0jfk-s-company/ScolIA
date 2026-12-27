# Socle 51, lot PBA4 (CPGE) : livraison

**Date :** 2026-12-12. **Migrations :** **3024** (convention avec l'université, inscription parallèle) et **3025** (trinômes, colloscope, colles, notes, heures, crédits), en fin de `MIGRATIONS` (règle 38). **Droits :** `postbac.cpge` (coordination) et `cpge.colles` (colleur), aucun rôle par défaut, établissement seulement. Serveur seulement (module `ent-db::postbac_pba4`), pas prêt pilote. Empilé sur le lot PBA2 (PR 431, unités post-bac).
**Conception :** `51_POST_BAC_APPRENTISSAGE.md` §10, §20.3 ; PBA-130 à 132, 134 à 141 ; R-PBA22 à 24, R-PBA29, R-PBA45 ; CPB-21, 25, 26, 27.

## Livré
* `cpge_convention_enregistrer` (PBA-130) : convention avec l'université pour une unité de nature `cpge` (contrôlée en base), sans chevauchement de dates.
* `cpge_inscription_declarer` (PBA-131) : une inscription parallèle par étudiant et par année ; une seconde déclaration confirme, ajoute le numéro étudiant (facultatif) ou l'attestation CVEC ; journal en ajout seul.
* `cpge_non_inscrits` (PBA-132, RP-12, R-PBA23) : étudiants de la CPGE sans inscription confirmée, **après le 31 décembre** de la rentrée ; la date de contrôle est un paramètre (aucune horloge machine).
* `cpge_trinome_creer` (PBA-134) : deux ou trois étudiants ; un étudiant n'est jamais dans deux trinômes (contrainte d'exclusion).
* `proposer_rotation` (fonction pure) et `cpge_colloscope_proposer` (PBA-135) : rotation hebdomadaire sans double réservation, version suivante en proposition ; `cpge_colloscope_publier` (PBA-136) : publication par un humain, la version précédente est remplacée et ses colles à venir annulées. Un colleur n'est jamais en deux lieux et un trinôme n'a jamais deux colles en même temps (exclusion en base).
* `cpge_colles_du_jour` (PBA-137) : un colleur ne voit que ses colles, la coordination toutes.
* `cpge_colle_noter` (PBA-138) : note ou absence d'un étudiant du trinôme, appréciation ; chaque saisie ajoute une version (CPB-27) ; la colle passe à « faite » et ses heures sont comptées une fois.
* `cpge_colle_reporter` (PBA-139, CPB-25) : report motivé, avec nouveau créneau et colleur remplaçant éventuels.
* `cpge_heures_mois` (PBA-140, R-PBA45) : heures par colleur et par mois, visibles du colleur concerné et de la coordination.
* `cpge_credits_attribuer`, `cpge_credits` (PBA-141, R-PBA24) : crédits annuels (0 à 60) décidés par une instance nommée, versions en ajout seul, jamais calculés.

## Hors du lot (à faire)
Transmission de la liste à l'université (PBA-133, échange du socle 9), attestation descriptive (PBA-142, socle 7), résultat de concours déclaré (PBA-143), lien de la note de colle avec une évaluation du socle 21 (R-PBA29 : la note a pour l'instant son propre historique), colleur vacataire sans compte actif (PBA-268, planning imprimable), routes HTTP, écrans web et mobile (colles du jour), événements du §23. Compte RLS : +10 (registre des données).

## Suite (26 décembre 2026) : PBA-133, 142, 143, 268 et colloscope web de l'étudiant
**Migrations 7760 à 7762.** Implémenté, tests écrits, **non compilé** au moment de la rédaction.
* PBA-133 : liste CPGE (aperçu, CSV, constat humain de transmission avec empreinte, trace en ajout seul). L'ENT n'envoie rien ; l'échange du socle 9 reste à faire.
* PBA-142 : attestation descriptive en PDF, contenu figé, versions ; coordination et étudiant concerné. Sans signature électronique (socle 7).
* PBA-143 : résultats de concours déclarés par l'étudiant ou la coordination, versions.
* PBA-268 : plannings PDF (par colloscope et colleur, y compris un vacataire sans compte ; colleur ; étudiant).
* Web : `/web/postbac/mon-colloscope` et sections de coordination sur `/web/postbac`. Mobile : inchangé (le colloscope y existe déjà).
* Reste : R-PBA29 (note de colle liée au socle 21).
