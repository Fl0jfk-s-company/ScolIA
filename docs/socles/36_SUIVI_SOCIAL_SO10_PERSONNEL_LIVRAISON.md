# Socle 36 (suivi social), lot SO10 — mobile côté personnel : livraison

**Date :** 2026-12-14. **Module :** `SUIVI_PERSONNEL` (Android) / `suiviPersonnel` (iOS), ordre d'affichage 232, profil personnel, visible pour qui a au moins un des droits `suivi.preoccupation.signaler`, `suivi.preoccupation.traiter`, `suivi.demande.traiter`, `suivi.rdv.gerer`. Complète le module élève « Parler à quelqu'un » (`36_SUIVI_SOCIAL_SO10_MOBILE_LIVRAISON.md`).

## Livré
* **Signaler** (SOC-141) : choisir un élève (recherche de la fiche allégée), le destinataire (cellule de protection, psychologue, assistant social), l'origine, le danger immédiat, puis décrire les faits. Rappel « faits, pas d'interprétation » et 15 / 17 avant le formulaire. Une coupure rejoue la même clé d'idempotence (aucun doublon).
* **À traiter** (SOC-146, SOC-156) : file des préoccupations (danger immédiat en tête, statut, escalade) avec lecture (tracée côté serveur), prise et orientation par code (information préoccupante, signalement, psychologue, assistant social, veille, sans suite avec motif codé) ; file des demandes « parler à quelqu'un » avec lecture, prise, réponse à l'élève et clôture.
* **Agenda** (SOC-150) : rendez-vous, passage à tenu, absent ou annulé selon l'état.
* Aucune notification, aucune lecture ni écriture par le cache hors ligne (R-SOC6) : le texte d'une préoccupation ne reste pas sur l'appareil. Le serveur reste seul juge : un onglet dont le droit ou le cercle manque répond « refusé » et l'écran l'affiche. Le nom de l'élève vient de la fiche allégée ; un élève protégé (404) s'affiche « Élève », sans indice.
* Cœur Android (`SuiviPersonnel.kt`) et iOS (`SuiviPersonnel.swift`) testés ; écrans Compose et SwiftUI ; une ligne dans chaque registre (modules et écrans). Aucune route serveur ajoutée.

## Vérifié, non vérifié
Vérifié : tests du cœur Android (`SuiviPersonnelTest`, `RegistreModulesTest`) en local avec `-Pscolia.coreSeulement=true`. **Non compilés en local** : les écrans Compose (Android SDK absent) et tout Swift (Xcode absent) ; la CI des deux plateformes en jugera.

## Hors du lot
Proposer un rendez-vous depuis le mobile, préoccupation hors ligne chiffrée, dossier d'information préoccupante, cellule de veille, fonds social, tout contenu clinique : restent sur le web.
