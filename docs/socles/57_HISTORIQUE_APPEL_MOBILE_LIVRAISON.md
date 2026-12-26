# Appel sur mobile : historique d'une ligne et incohérences (livraison)

Pas de nouveau module : deux lectures ajoutées à la feuille d'appel existante (Android et iOS). Aucune route serveur ajoutée.

| Étape | État |
|---|---|
| Découvert | oui : routes `GET /appels/{id}/lignes/{eleve}/historique` et `GET /appels/{id}/incoherences` sans client mobile (2026-12-25) |
| Implémenté | oui : cœur Kotlin et Swift, boutons Compose et SwiftUI (appel clos) |
| Testé | cœur Kotlin (`HistoriqueAppelTest`) en local ; Swift et Compose en CI |
| Validé / prêt pilote | non |

- « Historique » (par élève) : chaque changement d'état (avant → après, minutes de retard), horodaté, avec le canal (web, appli, appli hors ligne, système) et le motif. Le plus récent d'abord. Le serveur décide qui lit : intervenant de l'appel, vie scolaire, direction ; un refus se dit en une phrase.
- « Incohérences » (par appel) : élèves dont les états se contredisent (présent malgré une absence déclarée, absent puis présent, exclusion sans heure d'arrivée, présent alors qu'en sortie).
- Distinct de l'écran « Appels du jour » de la vie scolaire (`GET /vs/verification-appels`), qui reste inchangé.
- Lecture seule, rien gardé hors ligne. Délégation, exclusions et clôtures du cahier restent sur le web.
