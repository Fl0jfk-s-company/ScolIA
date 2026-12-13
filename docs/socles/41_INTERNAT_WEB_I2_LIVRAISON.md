# Socle 41 : internat web, appels de la nuit (livraison)

Statut : implémenté et testé en unitaire (logique pure) ; non validé en navigateur.

- Client : `ent-web-api/src/internat.rs` (appels, ouverture, vue, pointage, clôture, validation, cas de la nuit).
- Écrans : `/web/internat` (ouvrir un appel, appels de la nuit, cas) et `/web/internat/appels/:id` (vue par chambre, pointage par marque, clore, valider).
- Droits : entrée de menu pour `internat.lire` ou `internat.appel` ; le serveur reste juge.
- Élève protégé : jamais nommé à l'écran (testé).
- Écart connu : pas de « tous présents » par chambre, la ligne ne porte que le code de chambre.
