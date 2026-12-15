# Socle 12, lot AS8 : dispenses de présence et demandes de dispense

Migration **2294**. Réf. : `12_ASSIDUITE.md` §12, §17.7, §22.5 ; RA-27, R-AS4, DA-16, CA-21, CA-22, AS-160 à AS-163, AS-167.

## Principe

Une **dispense de présence** est une **décision de l'établissement** : l'élève n'est pas attendu à un cours (piscine, dernière heure, longue inaptitude acceptée par la direction…). Ce n'est **pas** une inaptitude : l'élève inapte (certificat médical, socle 34) reste **attendu**, y compris en EPS, et s'il manque c'est une absence ordinaire. Aucune donnée de santé n'est stockée ni affichée par ce lot : seulement un libellé neutre de 80 caractères au plus, rappelé à l'écran.

- **Sans présence requise** : à l'appel l'élève est « attendu ailleurs (dispensé) », jamais compté absent (R-AS4).
- **Avec présence requise** : l'appel propose « présent, dispensé de pratique » (`present_dispense`) ; s'il manque, absence ordinaire (CA-21).
- **Portée** : une matière (tous ses cours), un cours (créneau récurrent) ou une séance (un appel précis). Dates : jamais rétroactive, jamais au-delà de la fin de l'année scolaire (31 juillet), 366 jours au plus.

## Qui fait quoi (`ent-db/src/assiduite_as8.rs`)

| Geste | Qui | Route |
|---|---|---|
| Poser une dispense (matière, cours, séance) | vie scolaire, direction (`appel.corriger`) | `POST /assiduite/dispenses` |
| Dispense ponctuelle de **sa séance** (AS-162) | le professeur qui a la main sur l'appel | idem, portée `seance` |
| Terminer ou raccourcir (AS-163) | vie scolaire, direction | `POST /assiduite/dispenses/{id}/terminer` |
| Lister les dispenses (AS-167) | vie scolaire, direction | `GET /assiduite/dispenses?actives=` |
| Voir celles de son enfant | famille, élève | `GET /assiduite/dispenses/famille?eleve_id=` |
| Matières et cours de la classe d'un élève | personnel, famille | `GET /assiduite/dispenses/cibles?eleve_id=` |
| **Demander** une dispense (AS-161, DA-16) | responsable habilité, élève majeur | `POST /assiduite/demandes-dispense` |
| Décider une demande | vie scolaire, direction | `POST /assiduite/demandes-dispense/{id}/decision` |
| File des demandes | personnel ; famille pour son enfant | `GET /assiduite/demandes-dispense` |

La famille et l'élève **demandent, ils ne posent pas**. Une demande (matière ou cours, 120 jours au plus, à venir) attend la décision : accordée (la vie scolaire dit si la présence reste requise, ce qui pose la dispense) ou refusée (code `refusee_*` obligatoire). Une demande décidée après son début commence aujourd'hui, jamais rétroactivement. Une seule décision par demande ; pas de doublon de demande en attente, ni de dispense active identique sur les mêmes dates.

## Lien avec l'appel (AS2)

Le pré-remplissage de l'appel lit les dispenses applicables à la séance (par séance, cours ou matière du créneau) et les traite comme des **situations** : nature `dispense_presence` (rang 2, comme une sortie) ou `dispense_pratique` (rang 4 : une déclaration d'absence passe devant). L'identifiant de la situation de la ligne est celui de la dispense ; le libellé court est « dispensé » ou « dispensé de pratique » (sans motif, pour le professeur). Poser, terminer ou décider une demande rafraîchit les appels ouverts du jour.

## Historique

`ent_asd_dispense_version` : pose, raccourcissement, clôture, annulation (auteur, fin avant et après). La demande garde sa décision, son décideur et la dispense créée. Une dispense annulée avant son début n'est plus listée à la famille.

## Écrans

- Web : `/web/assiduite/dispenses` (lien depuis l'accueil Assiduité) : demandes à traiter (accorder « dispensé de venir » ou « présent, dispensé de pratique », refuser avec raison), dispenses en cours (terminer aujourd'hui), pose d'une dispense (recherche d'élève, matière ou cours de sa classe, dates, présence requise, libellé neutre).
- Mobile (Android et iOS) : module famille « Dispenses de présence » (ordre 137, profil famille), lecture seule des dispenses de chaque enfant ; l'appel affiche déjà « dispensé » ou « dispensé de pratique » (AS2).

## Limites assumées

- Le droit propre `dispenses.gerer` n'existe pas au catalogue d'actions : le lot réutilise `appel.corriger` (vie scolaire, direction). Le professeur d'EPS pose sa séance via son accès à l'appel. À séparer quand le catalogue sera revu.
- Le reflet d'une inaptitude du socle 34 à l'appel (AS-166) et l'alerte d'inaptitude de plus de trois mois (AS-165, R312-3) attendent le lot S2 de la santé : ce lot ne lit aucune donnée médicale.
- La portée « activité » (natation) se pose comme un cours ou une matière ; la dispense ponctuelle depuis l'écran d'appel mobile (AS-221) et la demande depuis le mobile restent sur le web (D-003) et dans un lot suivant.
- Pas encore d'événement de bus (`assiduite.dispense_posee`) ni d'avis à la famille à la décision ; l'ancienne table `ent_dispense_vs` (067) n'est pas reprise (le commentaire médical n'est volontairement pas migré).

## Tests

Unitaires : période valable (jamais rétroactive, pas au-delà de l'année), libellé neutre borné. Base (CI) : `tests_assiduite_as8.rs` (droits, contrôles, dispense de matière visible à l'appel, doublon, annulation et historique, dispense ponctuelle du professeur, absence ordinaire d'un élève présent requis, demande par la famille, décision, rafraîchissement de l'appel, refus codé). Web : textes et périodes. Kotlin et Swift : module famille, lecture, tri.
