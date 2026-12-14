# Socle 23 : « Mes bulletins » sur mobile (famille)

Module **Bulletins** (ordre 206, famille et élève), Android (`BulletinsScolaires.kt`) et iOS (`BulletinsScolaires.swift`), sans route serveur nouvelle.

- Liste des versions **publiées** du bulletin de chaque enfant (`GET /evaluations/eleves/{id}/bulletins`), la plus récente d'abord, avec le numéro de version et la date de publication.
- Détail du bulletin figé (`GET /evaluations/bulletins/{id}`) : matières (moyenne, moyenne de classe, coefficient, appréciation), moyenne générale, assiduité, mention et avis du conseil. Rien n'est recalculé : un chiffre absent s'affiche « — ».
- **PDF** : bouton « Voir le bulletin en PDF » (`GET /evaluations/bulletins/{id}/pdf`), affiché dans l'appli en mémoire (PdfRenderer sur Android, PDFKit sur iOS), aucun partage ni copie durable.
- **Profil élève** : un compte élève lit ses propres bulletins (`me.eleveId`) ; une famille choisit l'enfant.
- Le serveur juge le lien parent-enfant et le droit de recevoir les bulletins. Rien en cache hors ligne.

La **demande d'explication** (BUL-260) est couverte depuis le lot `23_BULLETINS_EXPLICATION_LIVRAISON.md` (serveur, web, mobile) : la famille ou l'élève pose une question sur le bulletin publié (formulaire avec confirmation, clé d'idempotence) et lit la réponse du personnel dans l'écran du bulletin. Le glossaire reste sur le web.

Vérifié localement : relecture seule (pas de Gradle ni de Xcode dans l'environnement) ; tests `BulletinsScolairesTest.kt` et `BulletinsScolairesTests.swift` pour la CI.
