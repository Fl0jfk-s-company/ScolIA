# Socle 5 — écrans web « Cours d'enseignement » (S4) et « Groupes » (S6) : livraison

**Niveau :** *implémenté + testé en natif* (modèle d'écran, alignement JSON avec le serveur) ; **non validé par Florian ; non prêt pilote** ; parcours navigateur (clavier, 375 px, axe-core) et test contre le vrai backend **non faits** dans ce lot.
**Écrans :** `/web/referentiel/cours` et `/web/referentiel/groupes` (sections du référentiel, `SECTIONS`). Routes serveur déjà versées (`structure_cours.rs`, `structure_groupes.rs`), inchangées. Livrés par la PR 413 ; cette note en tient la doc de livraison.

## Cours d'enseignement (`/web/referentiel/cours`)
- **Liste** de l'année (année courante par défaut) : filtre texte sans accents sur le cours, la classe ou le groupe ; « Seulement les cours sans professeur » ; « Afficher aussi les cours fermés » ; « Seulement les cours repris à vérifier ». Résumé « n cours affichés sur total ».
- **État d'un cours** : fermé (avec la date), sans professeur, en cours ; heures dites en heures et minutes ; source (création, reprise…) dite en clair ; badge « À vérifier » pour un cours repris.
- **Alerte de reprise** (`GET /structure/cours/reprise`) : ne dit que ce qui reste à traiter.
- **Professeurs du cours** (détail, droit de gestion) : liste des services, badge « Professeur principal ». Un professeur inconnu de l'annuaire n'affiche jamais son identifiant.
- **Poser un professeur** : choix dans l'annuaire du personnel ; case « Professeur principal de la classe (remplace le précédent) » **réservée aux cours d'une classe** (pas d'un groupe).
- **Fermer un cours** : date obligatoire, jamais antérieure à l'ouverture ; le message de succès signale les créneaux d'emploi du temps à reprendre.
- Boutons d'écriture selon `referentiel.gerer` (moteur) ; le serveur reste juge (403 affiché).

## Groupes (`/web/referentiel/groupes`)
- **Liste** de l'année : filtre texte sans accents (code, libellé), nature (enseignement, dispositif, activité, liste), « Afficher aussi les groupes fermés », « Seulement les groupes à revoir » (nature déduite à la reprise).
- **Effectif** dit « 18 élèves » ou « 18 élèves sur 20 » (capacité dite seulement si elle est fixée), badge « Complet » capacité atteinte ; mention « sans droits associés » pour une liste ; badge « Nature à revoir ».
- **Composition** (boîte « Composition du groupe ») : élèves du jour (nom, prénom, depuis le…, jusqu'au…) et nombre de cours ouverts.
- **Fermer un groupe** en deux temps : aperçu (rien n'est écrit) puis confirmation. L'aperçu ne montre que des nombres (appartenances closes, affectations futures annulées, responsables déchargés, cours fermés, créneaux d'emploi du temps à reprendre). Toute modification de la date invalide l'aperçu ; la boîte reste ouverte tant que la fermeture n'a pas réussi ; un aperçu qui revient après changement de date ou fermeture de la boîte est ignoré.

## Correctifs de contre-revue (PR 413)
Boîte de fermeture du groupe gardée ouverte en cas d'échec, course de l'aperçu, case « professeur principal » réservée aux classes.

## Hors de ce lot
Création et modification d'un cours ; création, composition (ajout et retrait d'élèves), demi-groupes et dédoublement d'un groupe ; tests navigateur et contre le vrai backend.
