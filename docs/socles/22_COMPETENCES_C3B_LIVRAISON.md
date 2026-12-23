# Socle 22 — lot C3b « éléments travaillés et état de période » : livraison

**Date :** 2026-12-05 — **Branche :** `claude/competences-c3b` (empilée sur C3a, PR 268). Migration **2447**.
**Niveau :** *implémenté + testé en local* ; CI : voir la PR ; non validé par Florian ; non prêt pilote.

## 1. Ce qui est fait
- **Éléments du programme travaillés** (CMP-143) : texte borné (600 caractères) un seul par (classe, matière, période), partagé entre les professeurs de la matière ; le professeur qui enseigne cette matière à la classe (ou la direction) le renseigne ; le corriger crée une version, l'ancien texte va à l'historique (déclencheur) ; un texte identique ne crée rien ; aucune suppression. Routes `GET /competences/classes/{id}/elements-travailles?periode_id=` et `PUT /competences/elements-travailles`. Aucune donnée d'élève.
- **Pas d'écrasement silencieux** : le corps du `PUT` porte `version_attendue` (la `version` lue ; absente ou `null` pour créer). Si elle diffère de la version en base (texte déjà créé ou corrigé par un autre), réponse **409** : relire puis renvoyer.
- **Droits** : écrire = saisie effective dans la matière ; lire = intervenir dans la classe (co-enseignant et suppléant compris). Les deux passent aussi par les groupes, inter-classes compris (`ent_groupe_classe`). La période doit recouvrir l'année de la classe.
- **Correction transverse (C2a, C3a)** : l'état d'une période se lit dans la machine d'états du socle 21 (`eva_periode_etat`, par classe), et non dans `ent_note_periode.statut` (figé, jamais modifié). Positionnement et annulation : refusés dès l'arrêt des notes ; synthèse : refusée dès les appréciations closes ; éléments travaillés : refusés au conseil tenu et à la clôture (§8.1). En écriture, l'état est verrouillé, et la période d'un positionnement suit la périodisation de la classe (semestres ou trimestres).

## 2. Reste du lot C3
Projets (EPI, AP, parcours), état de préparation du bilan périodique, aperçu, synthèses dans l'instantané d'arrêt du 21, droit dédié `competences.syntheses_valider`, reprise d'un autre groupe (CMP-144).
