# Socle 22 — lot C10 « compétences sur mobile », avec C7 : livraison

**Date :** 2026-12-12 — **Branche :** `claude/project-thread-kfoh0e` (même PR que les écrans web C7c). Serveur inchangé (routes de C1, C2 et C7a).
**Niveau :** cœur Android testé en local (`:core:test`, 13 tests du lot, tout le cœur vert) ; écran Compose, cœur et écran Swift **écrits mais non compilés ici** (ni SDK Android, bloqué par le réseau, ni Swift) : à valider par les jobs `mobile-android` et `mobile-ios-coeur` de la CI, l'interface SwiftUI sur Mac (`docs/MOBILE.md` §11). Non validé par Florian.

## 1. Ce qui est fait (Android et iOS, miroirs)
- **Module « Compétences »** : élève et famille (la famille avec le droit de voir les notes, R-C7) lisent ce que le serveur a publié, en mots, le plus récent par élément, sans les annulés ; le personnel qui a `competences.evaluer` cherche un élève, lit ses positionnements (annulés en dernier, historique d'annulation par motif codé) et positionne.
- **Positionner** : référentiel en vigueur, élément (non retiré, jamais un bloc), statut (jamais « absent » ni « dispensé », R-C5), niveau.
- **C7** : l'échelle propre de l'élément (CECRL, LSL, acquis) est lue à son choix et ses niveaux sont seuls proposés ; sans échelle propre, le choix de l'échelle de l'année reste proposé. **Motif interne obligatoire pour « non évaluable »**, interdit sinon ; lu du personnel seulement : la phrase famille et élève ne le contient jamais (testé).
- Écritures avec clé d'idempotence (rejouée tant que l'issue est incertaine, message de coupure explicite) ; aucune lecture par le cache hors ligne (préfixe `/competences/`) ; 403 et 404 sans oracle.

## 2. Non fait
Saisie hors ligne (CC-27 : refus explicite après l'arrêt, CMP-127 « hors ligne avec version » : à faire avec la file d'écritures différées de MB7), observation rapide depuis l'appel ou le cahier de textes, synthèses de période, éléments adaptés par un coordonnateur de dispositif (C7b, PR 471).

## Reprise sur ENT (2026-12-18)

La partie **mobile** de cette PR (modules `Competences` Android et iOS pour le personnel qui positionne) a été retirée de la fusion avec ENT : ENT a depuis remplacé les fichiers « registre » mobiles (`Capacites`, `Ecrans`, `Racine`) par le registre de déclarations (`RegistreModules`) et porte déjà la lecture des compétences par la famille (`CompetencesFamille`). Le module de positionnement par le personnel est **à refaire sur ce registre** (une `DeclarationModule` et un fichier par plateforme) ; les fichiers d'origine restent dans l'historique de la branche (commit `09320472e`).

### Mobile du personnel : repris sur le registre (2026-12-18)
Module « Positionner » (identifiant `POSITIONNER_COMPETENCES` / `positionnerCompetences`, ordre 236), visible pour le personnel qui a le droit `competences.evaluer` ; le serveur juge l'élève, la période et l'échelle. Un fichier par plateforme et par couche (`CompetencesPersonnel.kt`, `CompetencesPersonnel.swift`, écrans Compose et SwiftUI), une ligne de registre chacun. Recherche d'un élève, liste de ses positionnements (motif interne visible du personnel seulement, annulés en dernier), positionnement avec échelle imposée par l'élément (CECRL, LSL, acquis), annulation avec motif. Aucun cache hors ligne. La lecture famille reste `CompetencesFamille` ; l'élève n'a pas de module compétences dans ENT. Non vérifié ici : compilation des écrans Compose et SwiftUI (CI). Pas de fixtures de contrat pour ce module (à ajouter avec la saisie hors ligne).
