# Socle 22 — lot C1 « référentiels et paramètres » : livraison

**Date :** 2026-12-04 — **Branche :** `claude/competences-c1` (empilée sur le lot C0, PR 264) — **PR vers `ENT`**.
**Niveau :** *implémenté + testé en local* (PostgreSQL 16 local, base neuve, `--locked`, `ENT_ENV=test`) ; **CI GitHub : voir la PR** ; **non validé par Florian ; non prêt pilote.**
Migrations **2441**, **2442**, **2443** (plage imposée 2440–2459 du socle 22). Conception : `22_COMPETENCES.md` §17.1 (CMP-100 à CMP-112), §18 (R-C2, R-C3, R-C4, R-C17), §21, §23.1 (C1).

## 1. Ce qui est fait (serveur)

| Sujet | Contenu | Où |
|---|---|---|
| **Référentiel national** (CMP-100) | 8 composantes du socle (D. 311-7), 6 échelles (maîtrise du socle, maîtrise, atteinte, CECRL, livret du lycée, acquis), 6 types d'attestation ; données de référence **en lecture seule** (déclencheur sur `UPDATE` et `DELETE`) | `2441`, `GET /competences/national` |
| **Référentiels de l'établissement** (CMP-101 à CMP-103, 107, 109) | un référentiel a des **versions** ; un brouillon se modifie, une version publiée **ne change plus** (R-C3, gardé par la base) ; une seule version en vigueur à la fois, la précédente est retirée à la publication ; nouveau brouillon copié de la version en vigueur, **sans les éléments retirés** ; un élément publié se **retire** (jamais de suppression, il reste lisible, R-C17) ; item rattaché à une composante, contrôlé **à la publication** (R-C2) ; journal en ajout seul | `2443`, routes `/competences/referentiels…`, `/competences/versions/…`, `/competences/elements/…` |
| **Paramètres de l'année** (CMP-111, CMP-112) | mode (notes, positionnements, les deux), échelle (maîtrise, atteinte), méthode de synthèse (le plus récent, le meilleur), seuil d'éléments, délai d'ouverture du bilan, par niveau ; journal ; **figés** dès que `fige_le` est posé (au premier arrêt des notes, lot C3) ; en 3ᵉ, « positionnements seuls » refusé | `2442`, `GET` et `PUT /competences/parametres` |
| **Droits** | `competences.lire` (personnel qui lit les notes), `competences.referentiels_gerer` (direction, administrateur ; lot C0), `competences.parametrer` (direction, administrateur) ; tous à l'échelle de l'établissement ; aucun rôle codé en dur dans les routes | `actions.rs` (catalogue : 329 actions, placées après `CahierViser`) |
| **Événements** | `competences.referentiel_cree`, `.referentiel_publie`, `.element_retire`, `.parametres_modifies` ; enveloppe neutre (l'identifiant seulement) | `competences_c1.rs` |

Aucune donnée d'élève n'entre dans ce lot : pas de positionnement, pas de publication aux familles, pas d'IA.

## 2. Tests

`tests_competences_c1.rs` (ent-db, feature `labo`) : le national se lit (professeur, direction) et se refuse à la famille et à l'élève ; il ne se réécrit pas (cinq tentatives d'`UPDATE` et de `DELETE` refusées) ; parcours complet d'un référentiel (version vide refusée, item sans composante refusé à la publication, publication, ajout, modification, suppression et réécriture refusés après publication par le service **et** par la base, retrait, nouveau brouillon sans l'élément retiré mais avec les niveaux, une seule version en vigueur, journal en ajout seul) ; paramètres (droit, bornes, 3ᵉ, version, journal, figé).

## 3. Décisions prises sans question (D-069)

1. **3ᵉ reconnue par son code de niveau** (commençant par « 3 », ex. `3EME`) : la table des niveaux du socle 5 n'a pas de colonne de rang fiable pour cela. Prudent : en cas de doute le mode « notes » reste le défaut.
2. **Publication le jour de l'établissement** ; la version précédente est retirée la veille, **le jour même au plus tôt** (deux publications le même jour : la dernière l'emporte, aucune validité négative).
3. **Codes de composantes internes ScolIA** (`fra`, `lve`, `msi`, `arc`, `d2` à `d5`) : les codes de la spécification LSU ne sont pas vérifiés (CD8, interdit de coder dessus).
4. **Lecture des référentiels à tout le personnel qui lit les notes** (`competences.lire`) : un référentiel ne contient aucune donnée d'élève.

## 4. Reste pour le lot C1 et le socle 22

Hors de ce lot (suites de C1) : import tableur d'un référentiel (CMP-105), référentiel de diplôme avec aide IA (CMP-106, C9/C11), modèles fournis par ScolIA (CMP-108, à rédiger sur les programmes en vigueur), correspondance entre deux versions (CMP-114), usage des éléments (CMP-113), types d'attestation de l'établissement (CMP-115, lot C5), projets (CMP-116, lot C3). Écrans Leptos des référentiels (conception §20). Puis C2 (positionnements historisés) à C13.
