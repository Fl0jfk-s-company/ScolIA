# Socle 17, lot AN2a : cycle de vie des publications (livraison)

**Date :** 2026-12-06. **Conception :** `docs/socles/17_ANNONCES.md` (§9, §29 lot AN2 ; ANN-101, 102, 115, 141 à 143, 186, 240, 241). **Statut :** implémenté et testé en local (PostgreSQL 16) ; non validé par un utilisateur, pas prêt pilote. **Migration :** 2343. **Empilé sur AN1a** (PR 302, elle-même sur AN0).

## Ce que le lot apporte (API et service, aucun écran)

- **Quatre yeux** : `POST /publications/{id}/soumettre`, `…/valider` (avec l'empreinte de l'aperçu vu), `…/renvoyer` (commentaire obligatoire), `GET /publications/a-valider`. Le valideur est une **autre** personne de portée établissement (`annonces.publier` sans limite) ; l'auteur ne se valide jamais (service **et** contrainte en base). Obligatoire pour l'établissement entier ou au-delà de 200 personnes (S17-01) : la publication directe et la programmation refusent alors. Une soumise ne se modifie pas ; une renvoyée est privée de l'auteur, modifiable, resoumise. Jamais de validation automatique.
- **Programmation** : `…/programmer` (aperçu confirmé, 5 minutes à un an), `…/annuler-programmation` (retour à validée ou brouillon). L'exécution `pub_executer_echeances` (appelée par l'ordonnanceur d'établissement) recalcule l'audience avec le droit de l'auteur **au moment de l'envoi** ; variation de plus de 5 %, audience vide, droit perdu ou seuil de validation franchi : rien ne part, la publication attend sa reconfirmation (aperçu neuf puis publication, ou reprogrammation).
- **Affichage, expiration, épingle** : `PUT …/affichage`, `PUT …/epingle` (30 jours au plus, deux épingles au plus par destinataire, épinglées d'abord dans le fil). L'échéance fait passer à « expirée » : sortie du fil, la personne la retrouve dans l'historique.
- **Corrections** : `POST …/corriger`, nouvelle version avec motif ; forme (rien n'est renvoyé, la lecture reste) ou fond (avis neutre aux seuls lecteurs et notifiés, lecture à refaire). `GET …/historique` : versions (l'ancienne reste lisible) et journal.
- Le fil rend maintenant `statut`, `version`, `epinglee` ; une lecture est remplacée par la relecture après un correctif de fond.

## Règles de prudence tenues

- Une publication **validée ne se corrige pas seule** (une correction de « forme » pourrait masquer un changement de fond sans second regard) : elle se retire et se republie.
- Aucune nouvelle action du registre de droits : le valideur est le détenteur d'`annonces.publier` de portée établissement.

## Hors lot (AN2b et suivants)

Valider avec modification (co-auteur, ANN-148) ; délégation par rubrique (ANN-149) et `personne` D-020 ; correction d'une publication validée soumise à un second regard ; avis de retrait neutre aux notifiés et retrait « pour erreur d'audience » (R-PB14) ; avis d'organisation du soir (R-PB55/56) ; réglages S17-01 modifiables (200 personnes en constante) ; reprise de l'ancien module (AN1c) ; écrans Leptos (AN1b) ; branchement de `pub_executer_echeances` sur l'ordonnanceur.

## Tests

`ent-db/src/tests_publications_an2a.rs` (3 parcours : quatre yeux avec renvoi et auto-validation refusée ; programmation, échéance, reconfirmation, annulation ; épingle, expiration, corrections, historique) et 4 tests de domaine.
