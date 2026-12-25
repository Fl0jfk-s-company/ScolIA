# Socle 49 (paie) — livraison du lot RH17a : DSN mensuelle (génération et contrôle)

Nouveau crate **`ent-rust/crates/ent-dsn`** : fonctions pures, seule dépendance `ent-paie` (empreinte SHA-256). 22 tests d'intégration. Aucune migration, aucune route, aucun écran, aucun accès réseau.

- **Génération** (`generer`) : une `Declaration` (envoi, émetteur, établissement, organismes et bordereaux, individus, contrats, bases, cotisations, versements, rémunérations ; montants en centimes) devient le fichier de la norme NEODeS, une rubrique par ligne `S21.G00.30.002,'NOM'`, apostrophes doublées, caractères de contrôle neutralisés, ordre des blocs imposé, total de l'envoi calculé. Types : normale, néant (CRH-61), annule et remplace (ordre ≥ 1, R-RH61). Norme P26V01 ou P27V01. Sortie déterministe, avec empreinte.
- **Contrôle** (`controler_texte`, `controler_declaration`) : formats, longueurs, listes de codes, blocs obligatoires, répétés ou sans parent, totaux de l'envoi ; clé de Luhn des SIREN et SIRET, clé du NIR (Corse 2A, 2B), dates, rattachement de chaque base, cotisation et rémunération à un contrat, période de base dans le mois, doublons de NIR, de contrat et d'organisme, **cotisations agrégées = somme des cotisations individuelles** par organisme et code, versement de l'organisme = somme de ses bordereaux. Une anomalie ne contient jamais la valeur fautive (NIR, montant) : elle peut être journalisée (E14).
- **Dépôt** (`Fichier::deposable`) : R-RH55, aucun dépôt avec une anomalie bloquante ; une non bloquante doit être motivée par la gestionnaire.
- **Échéance** (`echeance_depot`) : le 5 ou le 15 du mois suivant (RR-34), reportée au jour ouvrable (week-end, onze jours fériés français dont Pâques, Ascension, Pentecôte).

## Limites (à lire avant tout usage)

- **[NV] Le dictionnaire des rubriques** (`dictionnaire.rs`, seul endroit à corriger) a été écrit d'après la structure NEODeS connue, **sans relecture du cahier technique** : net-entreprises n'est pas joignable depuis l'environnement de développement. Numéros de rubrique, longueurs, listes de codes et hiérarchie des blocs sont à confirmer. **Le lot n'est pas recetté** : critère K-RH4 (DSN-Val sans anomalie bloquante sur un mois fictif complet, puis plateforme éditeurs) non atteint.
- La brique locale **ne remplace pas DSN-Val** (RR-32) ; le protocole avec le GIP-MDS (Q-RH28) n'est pas engagé.
- Hors lot : adaptateur depuis les bulletins validés de RH12b (RH17b), persistance et droits `paie.dsn.generer` et `paie.dsn.deposer` (migration 2997), signalements d'événements, retours et CRM (RH18), dépôt machine à machine.

## Complément RH18a : signalements d'événements

Module `signalement` du même crate : `generer_signalement` écrit le fichier d'un arrêt de travail, d'une reprise ou d'une fin de contrat (nature 02, 04, 05 [NV]) pour un individu et un contrat, sans versement ni cotisation ; contrôle des dates (fin après le dernier jour travaillé, reprise postérieure, fin de contrat après le début, dernier jour payé), `delai_signalement` (connaissance + 5 jours, RR-35, R-RH20) et alerte **non bloquante** `SIGNALEMENT_EN_RETARD` (il faut déposer quand même, en motivant). Le motif d'arrêt est un code, jamais un diagnostic (R-RH6). 4 tests de plus (26 au total). Reste pour RH18b : import des retours (accusés, bilans, CRM nominatifs) et persistance.

## Complément RH18b : retours

Module `retour` : cycle d'état d'une déclaration (`deposer`, `appliquer` : accusé, bilan, CRM nominatif, CRM de cotisations), rattachement par l'empreinte du fichier déposé (retour d'une autre DSN refusé), bilan bloquant → `Rejetee` et tâche datée à J+2, non bloquant → `Acceptee` et tâche à J+10 (libellé sans donnée personnelle), validation des taux de prélèvement à la source (0 à 100 %), `taux_applicable` (taux CRM le plus récent à la date, sinon grille neutre), `ecarts_cotisations` (déclaré contre retenu par organisme et code). 5 tests de plus (31). **Non fait** : la lecture des fichiers de retour eux-mêmes (RH18c), dont le format réel est à consulter ; persistance (migration 2997).

## Complément RH17b : adaptateur depuis les bulletins

Module `adaptateur` d'`ent-dsn` : `adapter_bulletin` transforme un bulletin d'`ent-paie` (lignes de cotisation et de réduction, bases, net fiscal, net versé, heures) en bases, cotisations individuelles et versement de la DSN, selon un **paramétrage** rubrique → code de cotisation et organisme (CTP, retraite, prévoyance), jamais en dur. Une ligne sans correspondance fait échouer l'adaptation en les listant toutes (rien d'omis en silence). `agreger_organismes` produit un bordereau par organisme et par mois dont le versement égale la somme des cotisations. Test de bout en bout : bulletin → individu → organismes → fichier sans aucune anomalie. 4 tests.
