# Socle 46, lot DEM0 : instances, sièges et mandats saisis (livraison, première tranche)

**Date :** 2026-12-05. **Branche :** `claude/project-thread-w1hzzi` (partie de `ENT`). **Conception :** `docs/socles/46_INSTANCES.md` §8, §20.1, §22, §24.1 (branche `ent-socle-45-46-conception`, reprise ici avec `PERSONAS_46.md`, car non encore versée dans ENT). **Migrations :** 2920, 2921 (plage 2920–2939). `MIGRATION_TAG` inchangé.

DEM0 est volontairement petit : **mandats saisis à la main et ports de lecture**, avant toute élection. Les socles 13, 19, 23 et 42 attendent ces ports ; aucun écran, aucune élection, aucune séance, aucun vote ne sont créés ici.

## Ce qui change

| Élément | Livré |
|---|---|
| Référentiel (2920) | 8 types (CA, commission permanente, conseil de discipline, commission éducative, CVL, CVC, AG des délégués, conseil d'établissement du privé) avec collèges, règles de séance et modes de scrutin. Chaque type porte sa source et `verifie`. **Une règle non vérifiée reste `non_defini`** : le CA seul a un quorum codé (majorité des membres en exercice, convocation 8 jours, 1 jour en urgence, seconde réunion sous 5 à 8 jours, au moins 3 séances, vote secret sur demande, voix prépondérante). La visioconférence du CA reste vide (non confirmée). Lecture seule par déclencheur. |
| Instances et sièges (2921) | Une instance d'un type (un exemplaire par année) ou libre (sans collège ni règle). Sièges titulaires et suppléants (le suppléant désigne son titulaire), voix délibérative ou consultative lue au collège. |
| Mandats (2921) | Datés (`du`, `au_prevu`, `clos_le`), fondement (élection, désignation, de droit, tirage au sort). **Contrainte d'exclusion** : deux mandats ne se chevauchent jamais sur un siège. **Un élu exige son PV** (ou son scrutin, DEM1). Ni supprimé ni réécrit : seule la clôture se pose, une fois (motif codé). Le remplacement clôt l'ancien (`remplacement`) et ouvre le nouveau en une transaction. |
| Composition à une date (IVD-103, IVD-115) | Sièges, occupants (nom et prénom, jamais de coordonnées), vacances par collège, effectif délibératif en exercice, drapeau `complete`. Un suppléant vacant n'est pas une vacance. |
| Ports | `instances_composition`, `instances_mandats_de`, `instances_regle_quorum` (renvoie `quorum_requis = None` quand la règle n'est pas définie : aucun consommateur n'invente un quorum). |
| Droits | `instances.lire` (personnels), `instances.gerer` (direction, secrétariat), `mandats.saisir` (CPE : **mandats d'élèves seulement**, appliqué dans `ent-db`). |
| Événements | `instances.creee`, `instances.mandat_ouvert`, `instances.mandat_clos` (agrégat `Instance`, identifiants seulement). |
| API | `GET /instances/types`, `GET/POST /instances`, `GET /instances/{id}/composition?date`, `POST /instances/{id}/sieges`, `POST /mandats`, `GET /mandats/mes`, `POST /mandats/{id}/cloture`, `POST /mandats/{id}/remplacement`. |

## Choix par défaut, à relire

1. **Sources** : les règles du CA et des types « verifie = true » viennent de §5 de la conception, qui les a lues par fragments (`[V-rés]`) ; Q-IVD1 demande une relecture humaine mot à mot avant DEM3 à DEM6. Rien de plus que ce que §5 donne n'est codé.
2. **Sièges** : le nombre de sièges par catégorie d'établissement (`ref_instance_sieges`) n'est pas semé ; la direction crée les sièges de son instance. Le contrôle « composition attendue » contre le texte arrive avec DEM2.
3. **Régime de l'établissement** : non contrôlé à la création (un type du privé peut être créé dans un établissement public) ; sera lu au socle 5.
4. **Pièce** : `piece_id` est un identifiant du socle 7 sans clé étrangère (la table des pièces n'est pas stable) ; le contrôle d'existence viendra avec la conversion des saisies locales.

## Reste du lot DEM0 (non fait ici)

- IVD-107 (siège vacant déclaré), IVD-108 (représentant extérieur, personne de type tiers), IVD-109 (transfert des mandats de droit à un nouveau titulaire de fonction), IVD-110 (conversion des saisies locales du 13 et du 23), IVD-113 (export PDF de la composition), `ent_association` : lots suivants.
- Port `delegues(classe)` : arrive avec DEM1 (élection des délégués).
- Écrans Leptos et branchement des socles 13 et 23 sur `instances_mandats_de`.

## Tests

- `ent-db` `instances_dem0` (4, sans base) : quorum (majorité, non défini refusé), mandat en cours sur `[du, fin)`, contrôles d'ouverture.
- `ent-db` `tests_instances_dem0` (3, base locale) : référentiel lisible, non réécrit, règles non déduites ; parcours instance, sièges, mandats, composition, quorum, remplacement, clôture unique, chevauchement refusé par la base ; vie scolaire limitée aux élèves.

## Compteurs (règle 28)

Tables avec RLS **+ 3** (`ent_instance`, `ent_instance_siege`, `ent_mandat`), registre des données **+ 7** (dont 4 référentiels globaux), liste de `migrate.rs` **+ 2** (en fin de tableau), `Action::TOUTES` **+ 3** (329 devient 332), `AggregateKind::Instance`, sources de routes **+ 1**.
