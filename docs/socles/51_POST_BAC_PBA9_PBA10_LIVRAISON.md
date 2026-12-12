# Socle 51, lots PBA9 (suivi et livret) et PBA10 (mineurs, dérogations, référents) : livraison

**Date :** 2026-12-12. **Branche :** `claude/project-thread-mk1f9c`, sur ENT. **Migrations :** **3031** (suivi, livret, entretiens, alertes) et **3032** (dérogations, avis d'aptitude, référents), en fin de `MIGRATIONS` (règle 38). **Droits :** `apprentissage.livret` et `apprentissage.derogations` (aucun rôle par défaut ; catalogue d'actions +2).
**Conception :** `51_POST_BAC_APPRENTISSAGE.md` §14.2, §14.3, §20.8 ; R-PBA16, R-PBA17, R-PBA18, R-PBA25, R-PBA26, R-PBA40.

## Livré
* **PBA-220, 222** visites en entreprise : planifiée, confirmée par le maître d'apprentissage par son lien, réalisée avec compte rendu (drapeau `assiste_ia` quand le texte vient d'une proposition relue et validée par le formateur) ou annulée. Une visite close est figée ; elle ne se supprime pas.
* **PBA-221** confirmation par le maître d'apprentissage (`lien_visite_confirmer`) : seulement les visites de **son** contrat ; tout échec est le même « introuvable » (R-PBA16).
* **PBA-223, 224** livret en **ajout seul** (déclencheur) : une saisie est une version ; la valeur courante est la dernière par élément et par rôle (maître, formateur, apprenti). Le maître écrit par son lien, le formateur par le droit `apprentissage.livret`, l'apprenti dans **son** livret seulement. Le maître d'apprentissage ne voit que le livret, ses visites (sans compte rendu) et ses entretiens (R-PBA17) ; chaque consultation est journalisée (objets du journal des liens élargis par 3031).
* **PBA-225** entretien tripartite : brouillon tant qu'il n'a pas les trois signatures ; compte rendu figé dès la première ; signature jamais retirée ni remplacée ; suppression refusée une fois signé.
* **PBA-226** alerte de risque de rupture ou de difficulté, traitée une seule fois, jamais supprimée, jamais visible de l'employeur.
* **PBA-227, 228** registre des dérogations (preuve de date certaine obligatoire, échéance à 3 ans au plus, codes de travaux en table) ; retrait daté ; alerte d'échéance `derogations_a_echeance` (jour de l'établissement lu en base, variante `_le` à date explicite pour les tests ; J-30 par défaut).
* **PBA-229, 230** avis d'aptitude **sans aucune colonne de contenu médical** (R-PBA26) ; un nouvel avis s'ajoute, l'ancien ne se réécrit pas ; formation à la sécurité (date, formateur) et encadrant désigné.
* **PBA-231** `atelier_conformite` et `atelier_inscription_exiger` (R-PBA25) : un **mineur** (date de naissance inconnue = mineur) n'est conforme qu'avec dérogation valide à la date (non retirée, non échue), avis valide, formation faite et encadrant désigné ; la liste de ce qui manque est rendue. Un majeur n'est pas concerné.
* **PBA-232** référents handicap et mobilité : un seul par nature à une date (exclusion), le précédent est clos la veille.
* Routes `/apprentissage/*` (ent-api, avec session) et écran web `/web/apprentissage` (alertes à traiter, dérogations et échéances, référents).

## Hors du lot (à faire ensuite)
* **Route publique du maître d'apprentissage** (`lien_*` d'ent-db, prêts et testés) : demande une conception de la surface sans session (limitation de débit, résolution de l'établissement) ; non exposée ici volontairement.
* **Branchement de `atelier_inscription_exiger`** sur l'inscription à une séance d'atelier : la séance de travaux réglementés n'existe pas encore dans ENT ; la garde est prête.
* Formulaires web de saisie (planification de visite, livret, entretien, déclaration de dérogation, avis) : l'écran livré lit et traite ; la saisie passe par les routes.
* **Mobile** (livret de l'apprenti, visite pour l'enseignant) : non fait ici, le registre de modules mobile est en cours de refonte (PR 496).
* Événements `apprentissage.*`, rattachement à l'unité (PBA2, PR 501), génération de la tâche d'accompagnement.
Compte RLS : +8 (calculé au registre).
