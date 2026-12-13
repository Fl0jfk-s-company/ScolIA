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

## Limites assumées

- **Écrans mobiles** : le journal et l'envoi sont dans le cœur partagé ; le branchement dans l'écran d'appel (saisie sans réseau, indicateur « non envoyé », stockage chiffré effacé à minuit) reste à faire dans un lot suivant.
- Pas de lien avec la session d'appareil du socle 11 (appareil révoqué) ; l'avis aux familles d'un appel reçu après la demi-journée ne précise pas encore l'heure de la séance ; purge à trois mois non programmée ; la feuille d'appel web n'envoie pas encore un seul lot (fin de DA-22 côté web).
- Pas de tâche de vérification à la vie scolaire pour un lot refusé.

## Tests

Unitaires : règle des conflits (`decider`), jour acceptable. Base (CI) : `tests_assiduite_as10.rs` (droits, idempotence et rejeu, état inconnu, constat d'adulte, conflit puis décision, validation dans le lot, appel de plus d'un jour). Web : libellé de l'état proposé. Kotlin et Swift : journal, lot, bilan, persistance.
