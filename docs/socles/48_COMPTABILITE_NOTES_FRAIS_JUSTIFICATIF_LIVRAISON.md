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

- Téléchargement : `GET /comptabilite/notes-frais/{id}/lignes/{ligne}/justificatif/lien` rend un lien pré-signé court. La visibilité est celle
  de la note (R-CG54 : l'agent, le valideur, le comptable, le règlement après comptabilisation) : le serveur réutilise `cg_note_frais_a`, qui
  journalise la consultation d'un tiers (`note_frais_consultee`). Web : bouton « Voir le justificatif » sur chaque ligne.
- Mobile (module « Notes de frais », Android Kotlin/Compose et iOS SwiftUI, ordre 157, visible avec `achats.demander`, `achats.valider` ou
  `budget.voter`, sans route neuve hors celles ci-dessus) :
  - « Mes notes » (liste, détail, soumettre, annuler avec motif) et « À valider » (voir le justificatif, valider, renvoyer, refuser avec motif) ;
  - « Nouvelle » : une dépense (nature, date, libellé, montant TTC, TVA) avec **photo du ticket** (appareil photo, photothèque ou fichier PDF) ;
  - la photo est redressée, réduite à 2 000 px, recompressée en JPEG (la position GPS n'est donc jamais envoyée) puis déposée ; le serveur
    rend l'identifiant, joint à la ligne ; aucune copie n'est gardée (Android : fichier du cache supprimé après lecture ; iOS : en mémoire) ;
  - Android : `FileProvider` (`<authority>.fichiers`, dossier de cache `justificatifs/`), demande de la permission caméra au moment de la photo ;
  - contrat : `contrat/mobile/routes.d/notes_frais.txt` ; tests : `NotesFraisTest.kt`, `NotesFraisTests.swift`.

## Limites
- Un justificatif déposé puis non rattaché reste dans le stockage de l'établissement (purge : socle 7).
- Mobile : une seule dépense par note, sans trajet kilométrique ni ajout de pièce à une note existante (web). Pas de fixtures de contrat
  générées (`ContratModule`) : le décodage est testé sur des JSON écrits d'après les types serveur.

## Vérifié / non vérifié
**Non compilé ici : tout le mobile** (le build Android est bloqué dans cet environnement, pas de Swift) ; la CI Android et Mac le compile.
Vérifié : `clippy -D warnings` sur ent-db, ent-api, ent-types (lib), ent-web-api et ent-web-app (SSR et wasm `hydrate`), fmt web, tests natifs de
l'écran (7). **Non vérifié ici** : le test `cg6b_depot_du_justificatif` (labo, besoin de Postgres) ; la cible de test d'ent-db dépasse la
mémoire de la machine (`check --tests` tué).
