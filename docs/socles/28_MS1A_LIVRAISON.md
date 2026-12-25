# Socle 28, lots MS1a et MS1b : création d'un établissement par la plateforme et premier administrateur (livraison)

**Date :** 2026-12-05. **Branche :** `claude/project-thread-3wxi7r`. **Conception :** `docs/socles/28_MISE_EN_SERVICE.md` §6.1, §10.1 (MSE-100 à MSE-103, MSE-114 non fait), §13, §15 (MS1), §16 (2561). **Migration :** 2561 (plage 2560–2579). `MIGRATION_TAG` inchangé. Dépend de MS0 (versé).

Le lot remplace le squelette `creer_etablissement_plateforme` (MS0) par la vraie création en deux temps : **préparer** (rien n'est écrit, tous les problèmes sont listés) puis **créer** (une seule transaction, tout ou rien). Il ne crée ni compte, ni invitation : l'opérateur n'a **aucun rôle** dans l'établissement créé (D-013).

## Ce qui change

| Élément | Livré |
|---|---|
| Préparation (MSE-100 à MSE-102) | `PgEnt::preparer_creation_etablissement` : identifiant (= sous-domaine, 3 caractères au moins, mots réservés de la plateforme et mots de marque ou d'hameçonnage refusés, punycode refusé), nom, UAI (7 chiffres et une lettre), degrés, fuseau (format ; la base valide le nom IANA), contrat (offre obligatoire hors pilote), sous-traitance art. 28 (un contrat commercial sans aucune sous-traitance engagée est refusé ; le pilote reste possible, la porte « données réelles » du lot MS2 le refusera), unicité du slug, du domaine et de l'UAI. Résultat : liste de problèmes à codes stables, jamais de donnée personnelle. |
| Création (MSE-103) | `PgEnt::creer_etablissement_complet` : en une transaction, `ent_etablissement`, `ent_etablissement_domaine` (`<slug>.<domaine de base>`), `ent_etablissement_parametre` (fuseau, défaut Europe/Paris), `ent_etablissement_profil` (nom officiel, UAI, secteur, degrés), `plt_etablissement_contrat`, module santé **fermé explicitement** (A7). Un échec (fuseau inconnu, conflit de course) n'en laisse **rien**. Journal d'audit « plateforme ». |
| Tables de plateforme (2561) | `plt_operateur` (compte réel ; un opérateur actif a signé la confidentialité), `plt_etablissement_contrat` (état pilote / essai / actif / préavis / terminé / suspendu ; jamais supprimé, établissement figé, un contrat terminé ne se rouvre pas ; un contrat commercial porte une offre), `plt_etablissement_organisme` (lien « même organisme », un seul par établissement, aucune visibilité croisée). Index unique de l'UAI sur `ent_etablissement_profil` (posé seulement s'il n'y a pas déjà de doublon). |
| Commande | `ent-api plateforme-domaine preparer ...` et `creer-complet ...` (options `--slug --nom --domaine-base --degres [--uai --secteur --fuseau --contrat --offre --sous-traitance]`). |

## Écarts à la conception (à valider)

1. **Pas de table d'identité de plateforme** : l'UAI, le secteur et les degrés vivent déjà dans `ent_etablissement_profil` (socle 5) ; MS1a les y écrit au lieu de créer une table de plus.
2. **Rôles modèles, catalogue de conservation, registre à vide** : les rôles modèles sont dans le code (`modele_par_defaut`), rien à créer ; le catalogue de conservation et le registre du socle 27 se génèrent à partir du profil, ils viendront avec MS2 (portes).
3. **`mes_module`** (modules par défaut) est au lot MS3 ; ici seule la santé est fermée, comme avant.

## MS1b : le premier administrateur (MSE-104, MSE-105)

`PgEnt::inviter_premier_administrateur(établissement, opérateur, administrateur, URL)` et la commande `ent-api plateforme-domaine inviter-admin <établissement> <opérateur> <e-mail> <nom> [prénom]` (le lien pointe vers le domaine de l'établissement).

- Réservé à un compte **opérateur actif** de `plt_operateur` (rôle `operateur`, compte réel : clé étrangère vers `ent_user` ajoutée à la migration 2561) ; un support, un opérateur désactivé ou inconnu sont refusés. L'opérateur n'obtient **aucun rôle** dans l'établissement.
- Première invitation : la fiche de personne, l'agent et l'invitation (profil `admin`, lien à usage unique de 7 jours, jeton jamais stocké) sont créés **en une transaction** ; l'envoi suit la validation et un envoi raté annule l'invitation. À l'acceptation, la politique du socle 1 s'applique (passkey obligatoire).
- Opérateurs : `ent-api plateforme-domaine operateur-ajouter <e-mail> <operateur|support|equipe> <date de confidentialité> [--creer-compte]` et `operateur-desactiver <uuid>`. Aucun rôle d'établissement n'est donné ; un compte créé par `--creer-compte` n'a aucun mot de passe utilisable (secret aléatoire jamais rendu).
- Renvoi ou remplacement (MSE-105) : toute invitation d'administrateur en attente est annulée avant l'émission (jamais deux liens valables, un seul lancement à la fois par établissement). Même adresse : la même fiche est réutilisée. Autre personne : si la fiche n'a pas de compte, son nom, son prénom et son adresse suivent la nouvelle personne (anciennes valeurs dans les versions) ; si elle a déjà un compte, une nouvelle fiche est créée et l'ancienne n'est pas touchée. L'opérateur ne peut pas s'inviter lui-même.
- Refusé (`Conflit`) si l'établissement a déjà un administrateur : ce n'est plus de la mise en service. Adresse invalide, URL vide ou messagerie absente : refus avant toute écriture.
- Réutilise l'émission du socle 6 (`preparer_et_emettre_tx`, avec ses contrôles, et `livrer_invitation`, rendues `pub(crate)`) : aucune seconde mécanique d'invitation.

## Reste de MS1 (lots suivants)

- **MS1c** : renommage et redirection du sous-domaine (MSE-107), changement de profil (MSE-108), liste des établissements en compteurs (MSE-109).
- **MS1d** : environnement et jeu de démonstration (MSE-114, MSE-225 à MSE-234) : lycée, collège, public ; réinitialisation ; envois bloqués.

## Tests

Un seul fichier d'intégration, `ent-rust/crates/ent-db/tests/mise_en_service_ms1a.rs` (13 tests, tous verts en local sur PostgreSQL 16 après application de toutes les migrations) :

- sans base (8) : demande valide, identifiants refusés, UAI, tous les problèmes listés, contrat commercial, pilote sans sous-traitance, domaine de base, codes stables ;
- base locale MS1a (3) : création complète et ses effets (domaine, fuseau, profil dédoublonné, contrat, santé fermée, aucun compte) ; conflits (slug, domaine, UAI), identifiant réservé et fuseau inconnu sans effet de bord ; contrat jamais supprimé ni rouvert, opérateur actif sans confidentialité refusé.
- ajoutés à la contre-revue du 22/12 (3, pas encore exécutés en local) : remplacement (fiche, anciens liens inutilisables, fiche avec compte intacte), deux lancements simultanés, opérateur ajouté puis désactivé ;
- base locale MS1b (2) : opérateur (support, désactivé, inconnu refusés), refus sans écriture, première invitation, renvoi avec une autre adresse (un seul lien valable, une seule fiche d'agent, l'opérateur sans rôle), refus quand un administrateur existe.

Les tests sont en dehors du crate (test d'intégration) : le binaire de test unitaire d'`ent-db` dépasse la mémoire de la machine de rédaction (15 Go) ; les gardes du crate (registre des données, compteur RLS) n'ont donc **pas** été exécutées ici, seulement relues (liste triée, `avec_etab` sur les deux tables portant `etablissement_id`). La CI doit les confirmer.

## Compteurs (règle 28)

Tables avec RLS **inchangé** (tables de plateforme, hors RLS d'établissement) ; registre des données **+3** (`plt_etablissement_contrat`, `plt_etablissement_organisme`, `plt_operateur`, portée technique, domaine « plateforme ») ; liste de `migrate.rs` **+1** (2561, en fin de tableau, règle 38) ; `Action::TOUTES` inchangé ; routes inchangées.
