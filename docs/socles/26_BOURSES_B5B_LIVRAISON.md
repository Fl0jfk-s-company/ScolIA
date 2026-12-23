# Socle 26, lot B5b : délibération du conseil d'administration, fonds des cantines (livraison)

**Contenu** (migration 2524, plage 2520–2539 du socle 26) :

- **Table `brs_fonds_deliberation`** : numéro, date de séance, plafond voté (centimes) ; rattachée à un fonds ; ajout seul (`brs_ajout_seul`), RLS par établissement. Aucun élève : rien à pseudonymiser.
- **Règle** : une demande au fonds des cantines ne peut être accordée que si la **dernière délibération** couvre le plafond annuel du fonds : séance la plus récente, passée ou du jour (`ent_aujourdhui_etab`) ; à séance égale, la dernière saisie. Un vote plus bas remplace donc un vote plus haut, et une faute de frappe se corrige par une nouvelle ligne. Une séance future est refusée à la saisie. Contrôlée par le service (refus net, 409) et par un déclencheur de la base (même règle). Relever le plafond du fonds sans nouvelle délibération bloque les accords suivants ; le fonds social n'est pas concerné.
- **Routes** (dans `ent-api/src/bourses_b0.rs`, droit `bourses.gerer`, aucun nouveau droit) : `GET` et `POST /bourses/fonds/{id}/deliberations`.
- **Web** : section « Délibérations du conseil d'administration » dans `/web/bourses/fonds` (liste, ajout, rappel du plafond à couvrir pour les cantines).
- **Mobile** : aucun écran de personnel (D-003).

**Tests** : `le_fonds_des_cantines_n_accorde_rien_sans_deliberation_du_conseil_d_administration` et `seule_la_derniere_deliberation_passee_compte_pour_le_fonds_des_cantines` (`tests_bourses_b5.rs`, base en CI seulement : le binaire de test d'`ent-db` dépasse la mémoire d'un poste de 16 Go).

**Hors lot** : membres externes de la commission avec droit propre (décision de droit : `Action::TOUTES` est compté) ; pièce numérisée de la délibération (socle 7) ; rapprochement bancaire des versements (socle 25).
