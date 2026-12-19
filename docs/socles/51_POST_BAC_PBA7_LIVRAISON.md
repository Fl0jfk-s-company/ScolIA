# Socle 51, lot PBA7 (contrats d'apprentissage en lecture) et correctifs de la contre-revue PBA6 : livraison

**Date :** 2026-12-08. **Branche :** `claude/project-thread-ogx09k-pba7`, **empilée sur la PR 406** (PBA6 : l'essai se compte sur le calendrier d'alternance). À rebaser sur ENT quand la 406 est versée. **Migrations :** **3029** (trace des exceptions d'alternance) et **3030** (contrats), en fin de `MIGRATIONS` (règle 38). **Droit :** `apprentissage.contrats` (aucun rôle par défaut ; catalogue d'actions +1). Serveur seulement, pas prêt pilote.
**Conception :** `51_POST_BAC_APPRENTISSAGE.md` §12, §14.1, §20.6 ; R-PBA6, R-PBA7, R-PBA8, R-PBA9, R-PBA16, R-PBA18.

## Correctifs de la contre-revue de la 406
* Une exception individuelle qui remplace celle du même jour **laisse une trace** : journal `ent_alternance_exception_journal` en ajout seul, alimenté par un déclencheur (pose, remplacement, retrait ; aucun chemin d'écriture n'y échappe).
* `alternance_exception` refuse un élève qui n'est, ce jour-là, dans **aucun groupe doté d'un calendrier publié**.

## Livré (PBA7)
* PBA-190 `contrat_enregistrer` : copie de lecture (`cfa_externe`) ou contrat ScolIA ; durée de 6 mois à 3 ans ; SIRET d'exécution à clé de Luhn valide et de la **même entreprise** que l'employeur (même SIREN) ; un seul contrat ouvert par élève et par période ; numéro de dépôt unique dans l'établissement. L'identité (élève, source, début) ne se réécrit pas et le contrat ne se supprime pas (déclencheur).
* PBA-191, 193 `contrat_avancer` : projet → signé (**CERFA importé obligatoire**, R-PBA7) → transmis à l'OPCO → déposé (numéro) → en cours ; refus de dépôt puis retransmission. Chaque passage est un **fait daté en ajout seul** avec sa pièce.
* PBA-194 `contrat_avenant` (nouvelle fin dans les bornes, objet obligatoire). PBA-196 `contrat_rompre` : écrit importé obligatoire ; **pendant l'essai** (45 jours d'entreprise) l'état est `rompu_essai` sans motif, ensuite `rompu` avec un motif légal de la liste ; les liens employeur sont **révoqués** (R-PBA9). `contrat_terminer` clôt un contrat en cours. Un contrat clos est figé.
* PBA-195 `contrat_essai` : jours attendus **en entreprise** d'après le calendrier publié et les exceptions (R-PBA8), reste à courir, date estimée de fin (le 45e jour fait partie de l'essai), indicateur d'alerte à J-10.
* PBA-201, 202 `maitre_declarer`, `maitre_terminer`, `maitres_du_contrat`, `lien_ouvrir` (jeton rendu **une seule fois**, seule l'empreinte SHA-256 est gardée, 1 à 180 jours, réservé à un maître en fonction sur un contrat non clos), `lien_revoquer`, `lien_consulter` (route publique future : contrat, apprenti et calendrier des 60 jours à venir, **rien d'autre** ; tout échec est le même « introuvable » ; chaque consultation est journalisée), `lien_acces_resume`.

## Hors du lot
Rattachement à l'unité (PBA2, absent d'ENT : colonne `unite_id` non créée), création de l'employeur (déjà au socle 39 : le contrat référence `ent_entreprise`), signature des titulaires d'un apprenti mineur (socle 18), vérification que la pièce référencée existe au service documents (à faire à la route), alerte réellement envoyée au coordinateur, tâche d'accompagnement de l'apprenti en rupture, passage du statut daté à « apprenti sans contrat » (décision humaine), resynchronisation avec le CFA (PBA8), lecture par l'apprenti (PBA-199, avec les routes), événements `apprentissage.*`, routes et écrans. Compte RLS : +6.
