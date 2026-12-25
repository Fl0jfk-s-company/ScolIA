# Socle 30 (assistant IA), lot CH1c : routes `/ia/*` et écrans web (livraison)

**Date :** 2026-12-11. **Branche :** `claude/project-thread-gwslge`, empilée sur la PR 451 (CH1) et l'adaptateur Mistral de la PR 465 (CH8). **Migration :** aucune.

## Ce qui change
- **Routes** (`ent-api/src/ia.rs`, personnel seulement, droits relus par `ia_decider`) : `GET /ia/etat`, `GET|PUT /ia/reglages`, `POST /ia/coupe-circuit`, `PUT /ia/taches-ouvertes`, `GET|PUT /ia/fournisseur`, `POST /ia/taches/{tache}`.
- **Tâche `texte.reformuler`** (classe standard, C0, avec modèle, personnel) : reformule le texte tapé. Aucune donnée de l'ENT n'est jointe ; le texte est encadré comme une donnée ; panne = « indisponible », sans détail et sans repli ; `assistant.etat` répond sans modèle.
- **Journal** : chaque demande laisse une ligne (acteur, tâche, avec ou sans modèle, réponse ou non), **jamais le texte** (R-CH14).
- **Fournisseur** : Mistral en direct, clé `ENT_IA_MISTRAL_API_KEY` (et `ENT_IA_MISTRAL_MODELE`) dans l'environnement du serveur. L'écran des réglages pose ou clôt la ligne `ent_ia_fournisseur_autorise` (classe standard) ; il refuse de brancher si la clé manque.
- **Écrans** (`/web/assistant`, `/web/assistant/reglages`) : mention permanente, rendu en texte seulement, rien en `localStorage`, activer / couper (coupe-circuit), brancher le fournisseur, ouvrir ou fermer une fonction. Entrées de menu « Assistant » (`ia.utiliser`) et « Réglages de l'assistant » (`ia.parametrer`).
- DTO dans `ent-types::ia`, client dans `ent-web-api`.

## Parcours de démo
1. Administration : Réglages de l'assistant → Brancher le fournisseur → Activer l'assistant → ouvrir « Reformuler un texte ».
2. Personnel : Assistant → coller un texte → Reformuler.

## Hors lot (inchangé)
Conversations, brouillons et cartes (CH2 à CH5), compréhension des questions (CH6), aucune donnée d'élève, familles et élèves (CH12 et CH13).

## Vérifications
`cargo check -p ent-api` et `cargo check -p ent-web-app` verts ; `ent-ia` : 20 tests verts ; test de l'écran (`ia::modele`). Les tests `ent-db` et `ent-api` avec base tournent en CI.

## Lot CH2 (même PR) : journal de l'IA
Migration **2601** : `ent_ia_journal`, `ent_ia_journal_capacite`, `ent_ia_journal_donnee` (ajout seul, RLS, aucune colonne de contenu, sensibilité C3/C4 refusée par la base) et colonne `origine` du journal métier. Dépôt `ent-db/src/ia_journal.rs`, appelé par chaque demande `/ia/taches/*` dans la même transaction. Registre des données et compteur RLS (+3) mis à jour.

## Pile
Cette PR est empilée sur la PR 486 (CH4a/b, CH6a pur), elle-même sur la PR 451 (CH1) ; elle contient aussi la fusion de la PR 465 (adaptateur Mistral, `ent-ia-fournisseurs`) dont CH1c dépend.
