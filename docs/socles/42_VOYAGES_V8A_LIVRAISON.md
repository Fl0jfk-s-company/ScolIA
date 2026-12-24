# Socle 42 « Sorties et voyages » — lot V8a « délibération du CA » : livraison

Branche `claude/voyages-v8` (empilée sur V3a). Conception : `docs/socles/42_SORTIES_VOYAGES.md` §8.2, §8.3 (R-SV5), VOY-118, R-SV4.

**Statut : implémenté ; compilation vérifiée en local, tests de base exécutés par la CI uniquement** ; non validé par Florian, non prêt pilote.

## 1. Livré

- **Enregistrer la délibération du conseil d'administration** (`POST /voyages/{id}/deliberation`) : sens (favorable ou défavorable), date, référence, date de **transmission** à l'autorité de contrôle ; la date exécutoire est la transmission + **15 jours** (colonne calculée par la base). Historique en **ajout seul** (migration 733, RLS) : une correction est une nouvelle ligne, la plus récente fait foi. Pas de date future, transmission pas avant la délibération. Droit : `voyages.valider` (direction). Lecture : `GET /voyages/{id}/deliberation` (porteur, `voyages.valider`, `voyages.autoriser`).
- **Garde** : dans un établissement **public** (profil `secteur = public`), un **voyage** (avec nuitées) ne s'autorise (donc ne s'ouvre aux inscriptions payantes) que si sa dernière délibération est favorable et exécutoire. Sans profil, dans le privé ou pour une sortie sans nuitée : aucune garde (§8.2 : le privé suit le circuit du voyage sans `vote`).
- Journal de la sortie : `deliberation_enregistree` (sens, exécutoire le…, sans nom).

## 2. Limites assumées

L'état `vote` du §8.1 n'est pas ajouté à la machine d'états : la garde s'applique à l'autorisation, ce qui bloque la même chose (l'ouverture) sans toucher aux commandes existantes. Un établissement public sans profil renseigné n'a pas de garde : renseigner le profil (socle 5). Premier degré, délais de l'IEN, note d'organisation, FIJAIS et taux d'encadrement (V8b) : à faire.

## 3. Compteurs

`Action::TOUTES` inchangé. Tables avec RLS : base ENT **+ 1** (`ent_sortie_deliberation`). `MIGRATION_TAG` inchangé (733 < 6429). Migration 733 en fin de tableau (règle 38), additive.

## 4. Tests

`tests_voyages_v8.rs` : garde (sans profil, privé, public sans délibération, défavorable, non transmise, transmise depuis 10 jours, depuis 15 jours, une plus récente défavorable reprend la main, sortie sans nuitée hors garde) ; droits (professeur refusé, date future, transmission avant délibération, sens inconnu), ajout seul, parent refusé.
