# Socle 12 — lot AS7a (code) : retards, billets d'entrée, retards collectifs

**Date :** 2026-12-12 — **Niveau :** implémenté + testé (tests de base en CI) ; **non validé par Florian, pas prêt pilote.**
**Conception :** `12_ASSIDUITE.md` (AS-141 à AS-145, AS-149). **Migration 2290** (plage 2240–2259).

## Livré
- **Billet d'entrée numéroté** (`localisation.poser` : AED, accueil, vie scolaire) : enregistre l'arrivée tardive d'un élève avec un motif codé (transport, médical, famille, réveil, sans motif, autre). Numéro `AAAA-AAAA/NNNN`, séquentiel par établissement et année scolaire.
- **Correction des appels** : si l'élève était `absent` à une séance validée en cours à l'heure d'arrivée (horaires connus), la ligne passe en `retard`, les minutes sont calculées, la version monte et l'historique de ligne garde le geste (`billet_entree`). Sans séance en cours, les minutes sont à saisir.
- **Retard collectif** (car en panne, grève) : un lot d'élèves avec une cause ; hors compteur de retards répétés et sans billet.
- **Annulation motivée** (`appel.verifier`) : la trace reste (ajout seul).
- **Retards répétés** (`appel.verifier`) : élèves ayant au moins N retards comptés sur P jours (3 sur 30 par défaut). Un retard n'entre jamais dans le décompte des demi-journées.
- **API** (`assiduite_verification.rs`) : `GET/POST /assiduite/retards`, `POST /assiduite/retards/lot`, `GET /assiduite/retards/repetes`, `POST /assiduite/retards/{id}/annulation`, `GET /assiduite/eleves/{eleve_id}/retards`.
- **Web** : `/web/assiduite/retards` (billet, retard collectif, retards du jour avec annulation, retards répétés).

## Famille et mobile
- **Notification famille** : un billet compté publie l'événement de retard (`RETARD_DECLARE`) ; le moteur de notifications émet l'avis `vie_scolaire.retard_constate` (information, regroupable au résumé, canaux et préférences du socle 8). Un retard collectif de transport ne prévient personne.
- **Mobile (Android et iOS)** : module « Retards » (identifiant `RETARDS`, ordre 125), visible du personnel ayant `localisation.poser` : recherche de l'élève, heure d'arrivée, motif, minutes facultatives, confirmation avant envoi, liste des retards du jour. Premier module déclaré par le gabarit « déclaration + registre » (`RetardsModule`, une ligne dans `RegistreModules` et `RegistreEcrans`). L'empreinte de caractérisation ne change pas (le droit n'est pas parmi ses 12 atomes).

## Limites (à ne pas masquer)
1. Seuls les appels avec horaires (`heure_debut`/`heure_fin`) sont corrigés ; sinon les minutes sont saisies.
2. Pas d'impression du billet ; le billet n'est pas rejouable après une coupure réseau (message explicite à l'écran).
3. Pas d'entrée de menu web propre : écran atteint par l'adresse.
4. Retards collectifs, annulation et retards répétés : web seulement (D-003).
5. Interfaces Compose et SwiftUI non compilées dans le conteneur (cœur Kotlin testé ; Swift non compilé ici) : à confirmer par la CI mobile.
