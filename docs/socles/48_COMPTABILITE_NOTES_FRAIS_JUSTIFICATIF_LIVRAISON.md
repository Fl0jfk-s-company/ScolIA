# Socle 48 — dépôt du justificatif d'une note de frais : livraison

Date : 2026-12-19. Lot CG6b (suite). **Empilée sur les PR 653 (notes de frais) et 497 (pièces entrantes)** : elle réutilise le registre
`ent_objet`, la politique de fichiers et `ent_pdf::piece`. À verser après elles.

## Livré
- `POST /comptabilite/notes-frais/justificatifs` (`achats.demander`, celui de la note) : corps `{nom, contenu_base64}`, réponse 201
  `{objet_id, nom, mime, taille_octets}`. `objet_id` se place tel quel dans `justificatif_objet_id` d'une ligne.
- Serveur (`ent-db/comptabilite_justificatifs.rs`) : contrôle de forme et antivirus (échec fermé, fichier infecté **refusé**, aucune copie),
  PDF/PNG/JPEG/WebP seulement, PDF désarmé, JPEG nettoyé (métadonnées, position GPS comprises), stockage dans `ent_objet`, geste de journal
  `note_frais_modifiee` (détail « justificatif déposé »). Aucune migration : le geste existe déjà.
- Web (`/web/comptabilite/notes-frais`) : le champ « identifiant du fichier déposé » est remplacé par un choix de fichier (photo ou PDF) ;
  l'identifiant est rendu par le serveur et jamais saisi ; nom du fichier affiché, bouton « Retirer le justificatif », erreurs du serveur dites.

## Limites
- Un justificatif déposé puis non rattaché reste dans le stockage de l'établissement (purge : socle 7).
- Mobile : pas encore (photo + route ci-dessus ; à faire dans un lot mobile dédié, build Android requis).
- Pas de téléchargement du justificatif par le valideur dans cette PR.

## Vérifié / non vérifié
Vérifié : `clippy -D warnings` sur ent-db, ent-api, ent-types (lib), ent-web-api et ent-web-app (SSR et wasm `hydrate`), fmt web, tests natifs de
l'écran (7). **Non vérifié ici** : le test `cg6b_depot_du_justificatif` (labo, besoin de Postgres) ; la cible de test d'ent-db dépasse la
mémoire de la machine (`check --tests` tué).
