# Socle 5 — écrans web « Enseignements suivis par un élève » (S5) : livraison

**Niveau :** *implémenté + testé en natif* (modèle d'écran, alignement JSON avec le serveur) ; **non validé par Florian ; non prêt pilote** ; parcours navigateur (clavier, 375 px, axe-core) et test contre le vrai backend **non faits** dans ce lot.
**Écrans :** `/web/eleves/:id/enseignements` (lien « Enseignements suivis » dans l'en-tête de la fiche hub, pour qui peut lire le référentiel) et `/web/referentiel/enseignements-controle` (section du référentiel). Routes serveur déjà versées (`structure_offre.rs`), inchangées. Types partagés `ent-types::structure_enseignements` ; test d'alignement dans `ent-api/src/structure_offre.rs`.

## Enseignements d'un élève
- Choix de l'année (courante par défaut) et « Seulement les enseignements suivis ou en attente ». Résumé « n enseignements suivis, n en attente de décision ». Tri : en attente, suivis, puis historique.
- **Tableau** : enseignement, modalité, état (en attente de décision, suivi, refusé, retiré, quitté), dates (choisi le / depuis le / du … au …), détail (avis rendu, nature de la sortie et motif, source du choix). Le motif n'apparaît que si le serveur le communique (gestionnaires).
- **Contrôle des règles de choix** : alerte avec les écarts de l'ensemble suivi (bloquants d'abord), relue après chaque écriture.
- **Ajouter un enseignement** en deux temps : « Vérifier les règles » (aperçu, rien n'est écrit : écarts bloquants ou à savoir) puis « Ajouter ». Un écart bloquant empêche d'enregistrer ; seule la capacité atteinte peut être dépassée, par une case expresse (tracée au journal côté serveur). Toute modification de la saisie invalide l'aperçu ; un aperçu qui revient après un changement est ignoré. Les enseignements fermés ou déjà suivis ne sont pas proposés ; un enseignement quitté se rechoisit. Si le serveur refuse quand même (409), le message reprend l'erreur et les phrases des écarts, jamais le JSON brut.
- **Quitter un enseignement** : nature (changement en cours d'année, abandon en fin de première, départ, correction ; « offre fermée » est réservée à la fermeture de l'offre), motif obligatoire (300 caractères), dernier jour suivi facultatif et jamais antérieur au début. L'enseignement quitté reste dans l'historique avec sa nature et ses dates (R-S16).
- **Décider d'un choix en attente** (admission sur avis, test ou dossier) : avis, date d'effet, motif, acceptation ou refus ; case de dépassement de capacité. Le serveur exige un avis favorable pour accepter une offre non libre.
- **Historique** d'un enseignement (changements d'état, date d'effet, nature, motif).
- Boutons d'écriture selon `referentiel.gerer` (moteur) ; le serveur reste juge (403 affiché, périmètre D-022 en lecture).

## Contrôle des enseignements
- **Reprise des options** : héritées, reprises, à traiter (alerte s'il en reste).
- **Incohérences** de l'année entre enseignements suivis et groupes : comptage par cause (suit sans être dans un groupe, dans plusieurs groupes, membre d'un groupe sans suivre, enseignement par groupe sans groupe associé), tableau des 100 premières avec lien vers les enseignements de l'élève. Aucun nom d'élève n'est affiché ici.

## Hors de ce lot
Demandes de changement déposées par les familles (STR-100) ; contrôle d'achèvement du choix (`exiger_complet`) ; ajout et sortie de plusieurs enseignements en une fois ; tests navigateur et contre le vrai backend.
