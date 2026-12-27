# Socle 47 : pilotage de la direction sur mobile (lecture seule)

Empilé sur la PR 655 (PI4, routes `/pilotage/*`, branche `claude/pilotage-pi4`) : sans elle les routes n'existent pas. Ajoute **une seule route serveur** : `GET /pilotage/periodes?nature=` (droit `pilotage.lire`, périodes existantes, aucune n'est créée). Une seule appli par
plateforme (D-003) ; Android (`Pilotage.kt`, cœur et écran) et iOS (`Pilotage.swift`, cœur et écran). 

## Livré
- **Pilotage** (personnel avec `pilotage.lire`, ordre 283) : choix de la période (mois en cours, aujourd'hui, année scolaire : jamais un
  intervalle libre) et du profil de tableau (direction, adjoint, vie scolaire, secrétariat, gestion, inclusion) ; tuiles du modèle avec
  leurs valeurs ; comparaison à la même période de l'an dernier à la demande.
- Enchaînement, en lecture seule : `GET /pilotage/periodes?nature=` (le client retient la période qui contient aujourd'hui) →
  `GET /pilotage/tableau?profil=&periode_id=` → `GET /pilotage/comparaison?code=&periode_id=`. Aucune année à lire, aucune période créée ;
  sans période calculée l'écran le dit (le calcul de nuit les ouvre).
- Serveur : `ent-db/src/pilotage_periodes.rs` (`pilotage_periodes_lire`, droit `pilotage.lire`, cloisonné par établissement, 400 périodes au plus, les
  plus récentes d'abord), type `PeriodeLueDto` (`ent-types`), route `GET` ajoutée à `POST /pilotage/periodes` (`ent-api/src/pilotage.rs`).
- Contrat : `routes.d/pilotage.txt`, 3 fixtures `contrat/mobile/pilotage/`, `PilotageTest` (Kotlin), `PilotageTests` (Swift).

## Règles de diffusion (R-PI4, R-PI5)
Le serveur masque. Une cellule masquée n'a ni numérateur, ni dénominateur, ni taux dans la réponse : l'appli affiche « — » et la raison
(effectif trop faible, protège une autre cellule, source incomplète), **jamais un zéro ni un écart chiffré** (la comparaison n'affiche que les
deux côtés, « Non calculée » quand l'an dernier n'existe pas). Aucune donnée de personne. Rien en cache hors ligne.

## Limites
- Hors mobile (web) : paramétrage (masque, seuil), modèles, épingles, recalcul, catalogue complet.
- Les périodes viennent du calcul de nuit : tant que la nuit n'a pas ouvert la période du jour, l'écran affiche « Aucune période calculée ».

## Vérifié localement
`./gradlew -Pscolia.coreSeulement=true :core:test` : **vert**, dont `PilotageTest`. Écran Compose, cœur Swift et SwiftUI non compilés ici (pas de
SDK Android ni de Swift) : rejoués par la CI.
