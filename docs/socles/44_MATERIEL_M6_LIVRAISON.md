# Socle 44, lot M6 — mobile : scan d'étiquette et signalement de panne (2026-12-09)

Conception : `docs/socles/44_MATERIEL.md` (§3 « Professeur », §4.7 et §4.8, règle R-M9). Base : lots M1 à M5 (PR 419).

## Livré

### Serveur (aucune migration)
- `GET /materiel/biens/scan?etiquette=` : retrouve un bien par son étiquette pour **tout le personnel qui peut signaler** (`agenda.lieux.lire`), pas seulement le gestionnaire (la liste complète `GET /materiel/biens` reste réservée à `agenda.lieux.gerer`). Même vue que l'inventaire (`prete` seulement, jamais l'emprunteur). Étiquette inconnue ou d'un autre établissement : 404 identique.
- Les routes `POST` et `GET /materiel/interventions` (M1) sont inchangées : la demande ouverte sur un bien déjà signalé reste refusée en 409 (§4.7).

### Contrat mobile (socle 11)
- `routes.txt` : 3 routes ajoutées. Fixtures dorées `materiel_bien_scan`, `materiel_signaler`, `materiel_mes_demandes`, **générées par le banc serveur** (`tests_contrat_mobile.rs`, qui crée un bien, le retrouve par son étiquette, signale une panne puis relit les demandes) ; lectures `/materiel/interventions` et `/materiel/biens/scan` ajoutées à la matrice de parité web / appli.
- Les deux cœurs décodent ces fixtures (`ContratMb2Test`, `ContratClesTest`, `ContratMb2Tests`, `ContratClesTests`).

### Applis
- Module **Matériel**, proposé au personnel qui a `agenda.lieux.lire` à la portée établissement ; rangé dans « Plus » derrière l'appel, la messagerie et les notes.
- Cœurs `Materiel.kt` / `Materiel.swift` : lecture du code `MAT:<étiquette>` (contenu des étiquettes imprimées au lot M4 ; tout autre code est refusé avec un message clair), bornes identiques au serveur (description 1 à 1 000 caractères, lieu 1 à 120, étiquette 1 à 60, comptées en caractères Unicode), corps, intention d'écriture (clé d'idempotence gardée après un échec incertain), libellés.
- Écrans Compose et SwiftUI : scanner (zxing / AVFoundation, aucune nouvelle dépendance) ou saisir l'étiquette ; fiche de l'objet ; nature (panne, besoin, sécurité), urgence, description ; **confirmation avant envoi** ; « Mes demandes » avec l'avancement. Un objet sans étiquette se signale par son **lieu** (§4.8).
- La caméra ne sert qu'à lire un code : le texte d'usage iOS le dit.

## Testé
- Tests purs des deux cœurs (droits d'affichage, lecture du code, bornes, corps, intention, routes appelées, clé d'idempotence).
- Banc de contrat serveur et fixtures (voir ci-dessus).

## Limites
- Les interfaces Compose et SwiftUI ne sont pas compilées dans cet environnement (pas d'accès au dépôt Google Maven, pas de chaîne Swift) ; le cœur Kotlin est testé en mode « cœur seul » ; le cœur Swift n'a pas été exécuté ici et le sera par la CI iOS.
- Rien n'est validé sur appareil (caméra, TalkBack, VoiceOver).
- Le suivi (prise en compte, clôture) et la photo de la panne restent sur le web ; pas de notification de changement d'état (R-M7).
- Droits : toujours l'hypothèse [H] de la conception (`agenda.lieux.lire`), jusqu'aux actions `materiel.*` (Q-M1).
