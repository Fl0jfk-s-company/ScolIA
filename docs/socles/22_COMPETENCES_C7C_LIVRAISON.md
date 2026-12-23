# Socle 22 — lot C7c « écrans web : échelle propre, motif interne d'un non évaluable » : livraison

**Date :** 2026-12-12 — **Branche :** `claude/project-thread-kfoh0e` — **PR vers `ENT`**, sur le serveur de C7a (PR 456). Indépendant de C7b (PR 471).
**Niveau :** *implémenté + testé en local* (tests de logique d'écran, natifs) ; CI : voir la PR ; non validé par Florian.

## 1. Ce qui est fait (web)
- **Positionner** (`/web/competences/eleves/:id`) : à l'élément choisi, l'écran lit son échelle propre (`GET /competences/elements/{id}/echelle`). CECRL, LSL ou acquis : les niveaux de **cette** échelle sont proposés, avec la phrase « le référentiel l'impose » ; le choix « échelle de la classe » disparaît. Sans échelle propre ou lecture impossible : comportement de C2 (le serveur reste juge).
- **Non évaluable** : le choix du **motif interne** (allophone première année, adaptation liée à un dispositif, autre) est obligatoire, interdit pour les autres statuts (même règle que la base). Remplace le motif « autre » posé d'office par C7a.
- **Lecture du personnel** : le tableau des positionnements et la phrase lue par le lecteur d'écran affichent le motif interne. **La vue famille et élève ne l'affiche jamais** (testé).
- **Référentiel, version en brouillon** (`/web/competences/versions/:id`) : colonne « Échelle » ; sur un brouillon, droit « gérer les référentiels », choix de l'échelle (ou « échelle de l'année ») et enregistrement ; version publiée ou retirée : lecture seule. Blocs et éléments retirés : pas d'échelle.
- Client : `cmp_element_echelle`, `cmp_element_echelle_definir` ; types `EchelleElementDto`, `MOTIFS_NON_EVALUABLE`, `ECHELLES_ELEMENT`.

## 2. Tests
`competences_suivi::modele` : motif obligatoire pour un non évaluable, refusé ailleurs, échelle imposée, motif lu du personnel et absent de la phrase famille ; `competences::modele` : libellés et options d'échelle, blocs et retirés non réglables. 39 tests verts (`cargo test -p ent-web-app competences`).

## 3. Non fait : mobile
Les applis (Android, Kotlin ; iOS, Swift) n'ont **aucun** écran ni appel de compétences (socle 22, lot **C10**, « à faire »). Les écrans mobiles de C7 (niveau CECRL/LSL, motif interne) viennent donc avec C10 : y ajouter l'échelle de l'élément et le motif au moment de créer la saisie mobile du positionnement.
