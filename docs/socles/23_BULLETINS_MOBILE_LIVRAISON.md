# Socle 23 : « Mes bulletins » sur mobile (famille)

Module **Bulletins** (ordre 206), Android (`BulletinsScolaires.kt`) et iOS (`BulletinsScolaires.swift`), sans route serveur nouvelle.

- Liste des versions **publiées** du bulletin de chaque enfant (`GET /evaluations/eleves/{id}/bulletins`), la plus récente d'abord, avec le numéro de version et la date de publication.
- Détail du bulletin figé (`GET /evaluations/bulletins/{id}`) : matières (moyenne, moyenne de classe, coefficient, appréciation), moyenne générale, assiduité, mention et avis du conseil. Rien n'est recalculé : un chiffre absent s'affiche « — ».
- Le serveur juge le lien parent-enfant et le droit de recevoir les bulletins. Rien en cache hors ligne.

Non couvert : le profil élève (la fiche prévoit parent et élève), le PDF, le glossaire et la demande d'explication, qui restent sur le web.

Vérifié localement : relecture seule (pas de Gradle ni de Xcode dans l'environnement) ; tests `BulletinsScolairesTest.kt` et `BulletinsScolairesTests.swift` pour la CI.
