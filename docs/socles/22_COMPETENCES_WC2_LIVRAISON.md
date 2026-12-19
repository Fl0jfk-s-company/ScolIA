# Socle 22 — lot WC2 « écrans web des positionnements et des synthèses de période » : livraison

**Date :** 2026-12-10 — **Branche :** `claude/project-thread-hkimvv` — **PR vers `ENT`** (empilée sur la PR 344, lot WC1, dont elle réutilise les types de référentiel).
**Niveau :** *implémenté + testé en local* (modèle d'écran, rendu serveur, clippy `-D warnings`) ; **CI GitHub : voir la PR** ; **non validé par Florian ; non prêt pilote.** Aucune migration : le serveur est celui des lots C2 (migration 2444) et C3a, versés.
Conception : `22_COMPETENCES.md` §17.2 (CMP-125, CMP-128, CMP-129, CMP-140 à CMP-142), §18 (R-C1, R-C5, R-C6, R-C7). Conventions : `FRONTEND_LEPTOS.md` §12, §15, §17, §19.

## 1. Ce qui est fait

| Écran | Adresse | Qui (le serveur reste juge) | Contenu |
|---|---|---|---|
| Choisir un élève | `/web/competences/eleves` | personnel (menu « Compétences des élèves » pour qui a `competences.evaluer`) | recherche d'un élève ; le serveur ne rend que ceux que la personne peut évaluer |
| Positionnements d'un élève | `/web/competences/eleves/:id` (section « Positionnements ») | `competences.evaluer` sur l'élève | tableau (élément, date, état en toutes lettres, source, version), **actifs d'abord, annulés marqués et jamais cachés**, élément retiré signalé ; **saisie** (référentiel en vigueur → élément non bloc non retiré → statut → échelle → niveau → date facultative) ; **correction** = même saisie le même jour (nouvelle version, dite à l'écran) ; **annulation** avec motif codé obligatoire (jamais de suppression) ; **historique** des versions |
| Synthèses de période | même adresse, section « Synthèses de période » | idem | période (celle en cours par défaut), synthèses posées par matière avec **l'écart à la proposition signalé** ; **proposition calculée** avec son explication, sur demande, reprise d'un geste (jamais appliquée d'office) ; pose « validée » (niveau de maîtrise) ou « non évaluée » |

| Compétences travaillées (famille et élève) | même adresse | lien « voir les notes » (serveur) | **lecture seule**, publié seulement (R-C6) : le plus récent par élément, annulés écartés, en mots ; lien depuis le relevé expliqué |

Code : `ent-types::competences_suivi`, `ent-web-api::competences_suivi` (méthodes `cmpsv_*`), `ent-web-app::modules::competences_suivi` (`modele.rs` pur + `mod.rs` vues), `style/competences-suivi.css` (une ligne d'`@import`).

## 2. Règles tenues à l'écran

- **R-C5** : « absent » et « dispensé » ne sont pas proposés (liste fermée `STATUTS_POSITIONNEMENT`) ; un niveau si et seulement si « positionné », contrôlé avant l'envoi comme le fait le serveur.
- **Date** : vide = jour de l'établissement (décidé par le serveur) ; jamais dans le futur ; date invalide dite.
- **R-C1** : aucune suppression ; l'annulation exige un motif de la liste fermée ; un positionnement déjà annulé ne propose plus « Annuler ».
- **Synthèse** : « professeur absent » est un geste de la direction, non proposé ici (le serveur le réserve) ; une période fermée est refusée par le serveur et le message est affiché ; un élève introuvable ou non évaluable donne l'écran « Élève introuvable » (même écran, aucune différence révélée).
- Accessibilité : chaque ligne a une phrase complète (`phrase_positionnement`) utilisée comme libellé accessible des boutons ; l'état ne repose jamais sur la couleur seule ; tableaux repliés en cartes sous 640 px ; annonce `aria-live` des écritures.
- Aucun identifiant, droit ou route d'API dans le HTML rendu par le serveur (testé).

## 3. Tests

- `modele.rs` : 18 tests natifs (statuts sans absent ni dispensé, libellés couvrant les listes fermées, ordre des niveaux, éléments positionnables, niveau si et seulement si positionné, date future ou invalide, classement et décompte, phrases, synthèse et geste réservé, proposition et écart).
- `ent-web-server/tests/competences_suivi.rs` : rendu serveur des deux adresses (coquille, CSP à nonce, pas de style en ligne, `no-store`) ; aucune donnée d'élève ni code de droit dans le HTML.
- Suite `ent-web-app` : 984 tests verts ; clippy `-D warnings` (natif).

## 4. Limites assumées

- **Échelle de l'élève** : l'écran ne connaît pas l'échelle choisie pour le niveau de l'élève (maîtrise par défaut) ; il propose « Échelle de la classe » (maîtrise par défaut) et le serveur refuse un niveau d'une autre échelle, avec message. À affiner quand la fiche élève donnera le niveau.
- Lien évaluation ↔ élément, correction après arrêt des notes, publication explicite, vues famille et élève (R-C6, R-C7), import et reprise : lots suivants (C2b, C3b, C3c, C4 et suivants) ; projets du bilan périodique (C3b, C3c) en PR.
- Choix d'un élément par liste à plat (pas d'arbre) : suffisant tant que les référentiels restent de quelques dizaines d'éléments ; recherche dans la liste à prévoir au-delà.
- Parcours navigateur (clavier, 375 px, axe-core, lecteur d'écran) et test contre le vrai backend (positionner, corriger, annuler, 403 pour un rôle refusé) **à faire** ; la parité des types avec les vues d'`ent-db` repose sur `#[serde(default)]` et les champs inconnus ignorés, non encore gardée par un test de parité comme en C1.
- Compilation `wasm32` non vérifiée en local (cible absente) : à confirmer par la CI « Frontend Leptos ».
