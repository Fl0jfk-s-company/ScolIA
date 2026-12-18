# Socle 8 (D0) : préférences de notification sur mobile, livraison

**Date :** 2026-12-12. **Migration :** aucune ; **aucune route serveur ajoutée**. **Statut :** cœur Kotlin testé en local (141 tests) ; Compose rejoué par la CI Android ; Swift non exécuté ici, rejoué par la CI iOS cœur et la passe Mac ; **non validé sur appareil**.

Module **« Mes notifications »** (identifiant `NOTIFICATIONS`), pour **tous les profils** (avant « Mon compte », absent pendant l'enrôlement).

| Besoin | Réalisation |
|---|---|
| Choisir ses canaux | `GET|PUT /notifications/preferences` : e-mail, notification sur le téléphone, SMS (désactivé par défaut, consentement explicite) |
| Résumé quotidien | Au fil de l'eau ou un résumé par jour ; avertissement si ni e-mail ni push (rien à résumer) |
| Heures calmes | Début et fin (`22:00`, `22h30`), les deux ou aucune, différents ; mêmes bornes que le serveur |
| Savoir ce qui est parti | `GET /notifications/envois` : canal, statut, date (jamais adresse ni numéro) |

Les plafonds de l'établissement (`/notifications/plafonds`) restent sur le web. Gabarit des registres (PR 496) : un fichier de déclaration par module + une ligne alphabétique dans `RegistreModules` et `RegistreEcrans` ; l’empreinte de caractérisation ne retient que les 19 modules d’origine. `ApiClient.put` est `internal` (réservé aux modules du cœur ; le test de couverture des méthodes publiques n'est pas touché). Pas de fixture dorée ni de ligne dans `routes.txt`, comme les formulaires.

## Tests
Kotlin `NotificationsTest` (5) ; `CoreTest` : deux listes exactes de modules mises à jour. Swift `NotificationsTests` (miroir) et `CoreTests` mis à jour.
