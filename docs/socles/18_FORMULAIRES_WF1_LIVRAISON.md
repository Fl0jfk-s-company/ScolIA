# Socle 18 — lot WF1 (écrans web du moteur de formulaires) : livraison

Conception suivie : `docs/socles/18_FORMULAIRES.md` ; serveur livré par `18_FORMULAIRES_FO0_FO1_LIVRAISON.md` et `18_FORMULAIRES_FO2_FO3_LIVRAISON.md` (routes `/frm/*`, `/accords/*`, « pas d'écran »). Ce lot ajoute les **écrans Leptos** des routes `/frm/*`. Aucun changement serveur, aucune migration, aucune dépendance.

Code : `ent-types/src/frm.rs` (types JSON), `web/crates/ent-web-api/src/frm.rs` (client), `web/crates/ent-web-app/src/modules/frm/` (`mod.rs` liste, création, fiche, cycle de vie ; `construction.rs` sections, questions, conditions, audience ; `reponse.rs` réponse des familles et des élèves ; `modele.rs` logique pure testée), routes `/web/frm`, `/web/frm/a-repondre`, `/web/frm/:id`, `/web/frm/:id/eleves/:eleve`, navigation « Créer un formulaire » et « Formulaires à remplir ».

**Niveau** : compile (natif, `--locked`, clippy propre), tests unitaires de la logique pure et de la navigation ; **non validé dans un navigateur**, non validé par Florian.

## Ce que font les écrans

| Écran | Livré |
|---|---|
| Liste et création | formulaires de la personne (ou tous avec `formulaires.gerer`), création vierge (nature, unité de réponse, confidentialité, dates, relances), création depuis un des 5 modèles prêts |
| Fiche : réglages | titre, description, ouverture, échéance (jour entier, fuseau de Paris sans décalage de date), relances |
| Fiche : questions | sections, 14 types de questions (options et lignes de grille une par ligne, bornes, longueur, obligatoire, sensibilité C0 à C2), retrait, **conditions d'affichage** (une question selon l'option choisie à une autre), correction de libellé tracée après publication |
| Fiche : destinataires | lignes « inclure / exclure » sur l'établissement ou une classe, aperçu **en nombres** (visés, exclus, validation requise), jamais de noms |
| Fiche : cycle de vie | publier (avec « forme / fond » après une première version), soumission à validation au-delà du seuil, valider, refuser avec motif, reprendre, nouvelle version, dupliquer, clore, rouvrir, archiver, supprimer un brouillon jamais publié |
| Réponse (famille, élève) | liste « à traiter » (par enfant, sans nom : le contrat n'en porte pas) ; saisie de tous les types répondables, questions masquées selon les mêmes conditions que le serveur, remplacement d'une réponse annoncé |

L'écran n'ajoute **aucune règle** : droits `formulaires.*`, portée de l'audience, seuil de validation (200), sensibilité, conditions sans boucle, figement de la version publiée, répondant calculé, clôture et échéance sont ceux du serveur ; les gestes proposés suivent seulement le statut (le serveur reste juge).

## Limites (à lire)

1. **Questions « accord » (FRM-124)** : non créables ni répondables dans ces écrans (une réponse « accord » exige les usages de l'objet, non modélisés ici). Un formulaire qui en contient (modèle « sortie ») l'annonce et ne peut pas être complété par cet écran. Suite naturelle : lot WF2.
2. **Audience** : seuls « établissement » et « classe » sont proposés ; niveau, groupe et élève sont acceptés par le serveur mais sans sélecteur ici. Le serveur ne relit pas les lignes enregistrées : l'écran montre l'aperçu en nombres, et les lignes saisies remplacent les précédentes.
3. **Confidentiel** : le choix est transmis, mais la désignation du destinataire (un membre du personnel) n'a pas de sélecteur ; le serveur refusera un formulaire confidentiel sans destinataire.
4. **Co-auteurs** (`/frm/{id}/co-auteurs/...`), **désaccords et dossier de preuve** (`/accords/*`) : pas d'écran (pas de sélecteur de personne, pas de dossier d'élève dans ce lot).
5. **Résultats** : le serveur n'a pas encore de lecture des réponses par l'auteur (FO6) ; l'écran n'en montre pas.
6. **Anciens écrans** : `/web/formulaires` (consentements, `communication_s28.rs`) reste en service jusqu'au retrait de l'ancien module (FO13) ; les deux entrées de navigation coexistent.
7. Le contrat `GET /frm/a-repondre` ne porte pas le nom de l'élève : les enfants se distinguent par leur rang. Ajouter le prénom côté serveur serait un petit lot.
8. Aucune validation sur appareil ni dans un navigateur (pas de test navigateur ajouté).

## Lot WF2 (suite) : désaccords d'accord

Écran `/web/frm/desaccords/:eleve` sur les routes `/accords/eleves/{id}/desaccords`, `/accords/desaccords` et `/accords/desaccords/{id}/lever` : liste des désaccords d'un élève, déclaration d'un désaccord de famille (image, sortie, général), levée par une pièce du dossier (identifiant saisi) et un motif. Le serveur décide des droits, de la pièce et de l'état. Limites : pas de sélecteur de pièces, pas de lien depuis la fiche élève, non validé dans un navigateur.
