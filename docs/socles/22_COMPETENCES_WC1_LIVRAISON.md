# Socle 22 — lot WC1 « écrans web des référentiels et des paramètres » : livraison

**Date :** 2026-12-06 — **Branche :** `claude/project-thread-pbmlaz` — **PR vers `ENT`**.
**Niveau :** *implémenté + testé en local* (modèle d'écran, rendu serveur, parité des types) ; **CI GitHub : voir la PR** ; **non validé par Florian ; non prêt pilote.** Aucune migration : le serveur est celui du lot C1 (PR 266, versé).
Conception : `22_COMPETENCES.md` §17.1 (CMP-100 à CMP-112), §20 (écrans clés). Conventions : `FRONTEND_LEPTOS.md` §12, §15, §17.

## 1. Ce qui est fait

| Écran | Adresse | Qui (le serveur reste juge) | Contenu |
|---|---|---|---|
| Référentiels | `/web/competences/referentiels` | lecture `competences.lire`, création `competences.referentiels_gerer` | liste (version en vigueur, brouillon ouvert), création confirmée d'un référentiel, référentiel national en lecture seule (composantes, échelles, attestations) |
| Un référentiel | `/web/competences/referentiels/:id` | idem | versions de la plus récente à la plus ancienne, **ouverture d'un brouillon** copié de la version en vigueur (un seul brouillon à la fois) |
| Une version | `/web/competences/versions/:id` | idem | éléments en arbre (parents avant enfants, rien ne disparaît même en cas de parent absent), ajout dans un brouillon, **publication confirmée** avec obstacles dits à l'avance (version vide, item sans composante), suppression (brouillon) ou **retrait** (version publiée, jamais de suppression, R-C17) |
| Paramètres de l'année | `/web/competences/parametres` | lecture `competences.lire`, réglage `competences.parametrer` | par niveau : mode, échelle, méthode de synthèse, seuil, ouverture du bilan ; niveaux non réglés montrés avec les valeurs par défaut de la base ; niveau **figé** signalé et réglage désactivé ; en 3ᵉ le mode « positionnements seuls » n'est pas proposé |

Menu : une entrée « Référentiels de compétences » pour qui possède `competences.referentiels_gerer` ou `competences.parametrer` (la lecture s'atteint depuis l'écran).

Code : `ent-types::competences` (types et listes fermées), `ent-web-api::competences` (méthodes `cmp_*`), `ent-web-app::modules::competences` (`modele.rs` pur + `mod.rs` vues), `style/competences.css`.

## 2. Tests

- `modele.rs` : 14 tests natifs (code, bornes, brouillon et version en vigueur, arbre et boucles de parents, ajout d'élément, obstacles à la publication, gestes supprimer/retirer, 3ᵉ, bornes du réglage, libellés couvrant toutes les valeurs).
- `ent-web-server/tests/competences_c1.rs` : rendu serveur des quatre adresses (coquille, CSP, pas de style en ligne), aucune donnée ni code de droit dans le HTML du serveur.
- `ent-db` `tests_competences_c1` : **parité** des listes fermées et des bornes avec `ent-types` (les écrans les contrôlent avant l'envoi) et relecture JSON des vues du serveur et des commandes du web.
- Clippy `-D warnings` (serveur, tests, wasm), formatage, 768 tests de `ent-web-app`.

## 3. Reste pour les compétences côté web

Hors de ce lot : modification d'un libellé d'élément (route `PUT /competences/elements/{id}` non câblée), niveaux d'un élément, import tableur et correspondance entre versions (suites de C1), positionnement des élèves (C2, routes serveur versées), synthèses de période (C3a), projets et éléments travaillés (C3b, C3c, PR en cours). Parcours navigateur (clavier, 375 px, axe-core, lecteur d'écran) à faire avant de déclarer les écrans accessibles.
