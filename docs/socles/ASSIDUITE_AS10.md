# Socle 12, lot AS10 : appel hors ligne (journal d'opérations, lot idempotent, conflits)

Migration **2293**. Réf. : `12_ASSIDUITE.md` §9.4, R-AS9 à R-AS11, CA-06, CA-07, CA-45, CA-47, AS-134.

## Principe

Le téléphone note chaque geste comme une **opération** (`operation_id` UUID généré sur l'appareil, élève, état, minutes ou lieu, heure de l'appareil, version de base de la ligne) et l'envoie **par lot** au retour du réseau (`POST /assiduite/appels/{id}/lot-hors-ligne`, au plus 200 opérations, avec la validation « Appel fait » en option).

## Ce que fait le serveur (`ent-db/src/assiduite_as10.rs`)

1. **Droits relus** à la réception (pouvoir pointer cet appel : intervenant, délégué, vie scolaire) ; sinon le lot entier est refusé.
2. **Une seule application** par `operation_id` : un lot reçu deux fois rend les mêmes résultats (`rejouee`), sans nouvelle écriture ; un identifiant réutilisé pour un autre élève ou un autre appel est refusé.
3. **Jour** : seuls l'appel du jour et celui de la veille acceptent des opérations (R-AS11) ; au-delà, `refusee` (`trop_ancienne`) et la vie scolaire corrige.
4. **Jamais d'écrasement** : si la ligne a changé depuis la version de base, l'opération est `compatible` quand il n'y a rien à écrire (déjà dans cet état ; un constat d'adulte, présent, retard, localisé, attendu ailleurs, dispensé, l'emporte sur « absent », R-AS10), sinon `conflit`. Les gestes successifs d'un même appareil sur un même élève ne se contredisent pas entre eux.
5. **Appel déjà validé** par un autre intervenant : rien n'est écrit ; même état ou constat d'adulte = `compatible`, sinon `conflit` (le premier validé fait foi, CA-07).
6. Les écritures passent par le pointage ordinaire (historique, canal `hors_ligne`) ; la validation demandée dans le lot suit les opérations (avis aux familles émis à la réception).
7. **Vie scolaire** (`appel.corriger`) : `GET /assiduite/conflits-hors-ligne`, puis `POST …/{operation_id}/decision` : `appliquer` (motif obligatoire, correction historisée) ou `ecarter`, une seule fois.

## Écrans

- Web : `/web/assiduite/conflits` (lien depuis l'accueil Assiduité) : liste des conflits, appliquer avec motif ou écarter.
- Mobile (Android et iOS) : cœur du journal local `JournalAppelHorsLigne` (notation des gestes, lot, bilan, export et import pour la persistance, effacement), appel d'API, textes d'écran ; tests Kotlin et Swift.
- Mobile, écran d'appel (Android Compose et iOS SwiftUI) : un geste qui échoue faute de réseau est noté dans le journal (« enregistré sur le téléphone, non envoyé », compteur et bouton « Envoyer maintenant ») ; tant que des gestes attendent, les suivants s'ajoutent au journal dans l'ordre et tout part en un lot ; « Valider l'appel » avec des gestes en attente valide dans le même lot. Journal relu au démarrage, stocké dans le cache chiffré de l'appli, expirant à minuit, effacé à la déconnexion, à la perte de session et à l'oubli de l'établissement (R-AS32).

## Ouvrir l'appel sans réseau

- `GET /appels/preparation` : les séances **du jour** de la personne (titulaire ou remplaçante) avec les noms des élèves, sans ouvrir aucun appel. Le mobile la garde chiffrée jusqu'à minuit dès l'ouverture de l'écran d'appel (R-AS32).
- Sans réseau, la feuille est reconstruite de cette liste (tout le monde présent) ; les gestes et la demande de validation vont au journal. Au retour du réseau, l'appel s'ouvre au serveur puis le lot part ; un lot sans geste, avec la seule validation, est accepté.
- La feuille préparée ne porte ni les consignes ni les situations connues (sortie, infirmerie) : elles s'appliquent à l'ouverture au serveur, et un constat d'adulte l'emporte sur un « absent » (R-AS10).

## Conservation

Le journal des opérations reçues est effacé après trois mois (tâche `appel.operations.purge`), dit à la page des durées de conservation.

## Limites assumées

- **Écrans mobiles** : l'écran d'appel doit avoir été ouvert une fois dans la journée avec du réseau (préparation de la liste) ; la version de base de la ligne n'est pas encore transmise par l'écran (le serveur compare alors à son propre suivi) ; Compose et SwiftUI ne sont compilés que par la CI.
- Pas de lien avec la session d'appareil du socle 11 (appareil révoqué) ; l'avis aux familles d'un appel reçu après la demi-journée ne précise pas encore l'heure de la séance ; la feuille d'appel web n'envoie pas encore un seul lot (fin de DA-22 côté web).
- Pas de tâche de vérification à la vie scolaire pour un lot refusé.

## Tests

Unitaires : règle des conflits (`decider`), jour acceptable. Base (CI) : `tests_assiduite_as10.rs` (droits, idempotence et rejeu, état inconnu, constat d'adulte, conflit puis décision, validation dans le lot, appel de plus d'un jour). Web : libellé de l'état proposé. Kotlin et Swift : journal, lot, bilan, persistance.
