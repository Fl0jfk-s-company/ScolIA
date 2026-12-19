# Socle 47 : pilotage de la direction sur mobile (lecture seule)

Empilé sur la PR 655 (PI4, routes `/pilotage/*`, branche `claude/pilotage-pi4`) : sans elle les routes n'existent pas. Une seule appli par
plateforme (D-003) ; Android (`Pilotage.kt`, cœur et écran) et iOS (`Pilotage.swift`, cœur et écran). **Aucune route serveur nouvelle.**

## Livré
- **Pilotage** (personnel avec `pilotage.lire`, ordre 136) : choix de la période (mois en cours, aujourd'hui, année scolaire : jamais un
  intervalle libre) et du profil de tableau (direction, adjoint, vie scolaire, secrétariat, gestion, inclusion) ; tuiles du modèle avec
  leurs valeurs ; comparaison à la même période de l'an dernier à la demande.
- Enchaînement : `GET /referentiel/annees-statut` (année courante) → `POST /pilotage/periodes` (ouvre ou retrouve, idempotent, clé rejouée)
  → `GET /pilotage/tableau?profil=&periode_id=` → `GET /pilotage/comparaison?code=&periode_id=`.
- Contrat : `routes.d/pilotage.txt`, 4 fixtures `contrat/mobile/pilotage/`, `PilotageTest` (Kotlin), `PilotageTests` (Swift).

## Règles de diffusion (R-PI4, R-PI5)
Le serveur masque. Une cellule masquée n'a ni numérateur, ni dénominateur, ni taux dans la réponse : l'appli affiche « — » et la raison
(effectif trop faible, protège une autre cellule, source incomplète), **jamais un zéro ni un écart chiffré** (la comparaison n'affiche que les
deux côtés, « Non calculée » quand l'an dernier n'existe pas). Aucune donnée de personne. Rien en cache hors ligne.

## Limites
- Ouvrir la période demande `pilotage.parametrer` et lire l'année scolaire le droit de lecture du référentiel : un profil qui n'a que
  `pilotage.lire` verra le refus du serveur. Une route de lecture des périodes existantes (ou une période courante servie par le tableau) lèverait ce cas : question serveur ouverte.
- Hors mobile (web) : paramétrage (masque, seuil), modèles, épingles, recalcul, catalogue complet.

## Vérifié localement
`./gradlew -Pscolia.coreSeulement=true :core:test` : **vert**, dont `PilotageTest`. Écran Compose, cœur Swift et SwiftUI non compilés ici (pas de
SDK Android ni de Swift) : rejoués par la CI.
