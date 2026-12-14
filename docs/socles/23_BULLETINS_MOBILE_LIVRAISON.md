# Socle 23 : « Mes bulletins » sur mobile (famille)

Module **Bulletins** (ordre 206, famille et élève), Android (`BulletinsScolaires.kt`) et iOS (`BulletinsScolaires.swift`), sans route serveur nouvelle.

- Liste des versions **publiées** du bulletin de chaque enfant (`GET /evaluations/eleves/{id}/bulletins`), la plus récente d'abord, avec le numéro de version et la date de publication.
- Détail du bulletin figé (`GET /evaluations/bulletins/{id}`) : matières (moyenne, moyenne de classe, coefficient, appréciation), moyenne générale, assiduité, mention et avis du conseil. Rien n'est recalculé : un chiffre absent s'affiche « — ».
- **PDF** : bouton « Voir le bulletin en PDF » (`GET /evaluations/bulletins/{id}/pdf`), affiché dans l'appli en mémoire (PdfRenderer sur Android, PDFKit sur iOS), aucun partage ni copie durable.
- **Profil élève** : un compte élève lit ses propres bulletins (`me.eleveId`) ; une famille choisit l'enfant.
- Le serveur juge le lien parent-enfant et le droit de recevoir les bulletins. Rien en cache hors ligne.

Non couvert : la **demande d'explication** (BUL-260, adressée au professeur principal et tracée). Aucune route ni table n'existe encore côté serveur (`bul_demande`, prévue au §24 de la conception) : c'est un lot serveur, web et mobile à part ; l'écran renvoie vers le web en attendant. Le glossaire reste aussi sur le web.

Vérifié localement : relecture seule (pas de Gradle ni de Xcode dans l'environnement) ; tests `BulletinsScolairesTest.kt` et `BulletinsScolairesTests.swift` pour la CI.
