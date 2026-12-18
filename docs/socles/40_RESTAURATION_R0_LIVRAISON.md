# Socle 40, lot R0 : correctifs urgents de la restauration (livraison)

**Date :** 2026-12-04. **Branche :** `claude/project-thread-zam60h`. **Conception :** `docs/socles/40_RESTAURATION.md` §26.1 (branche `ent-mc0hoe`). **Statut :** implémenté et testé en local (labo PostgreSQL 16). **Migrations :** 2800, 2801, 2802 (plage 2800–2819 du socle 40). `MIGRATION_TAG` inchangé (6434).

Ce lot ferme les failles du code Rust existant de la cantine avant tout lot fonctionnel (R1 et suivants). Il ne crée aucun écran.

## Ce qui change

| # R0 | Défaut | Correctif livré |
|---|---|---|
| 1 | RR-01 : un passage pouvait avoir **n'importe quelle date** et il était facturé | Le jour d'un passage est **aujourd'hui (Europe/Paris)** ; un jour passé se saisit **a posteriori** par le personnel de gestion, avec une **cause codée**, dans un délai de 7 jours ; un jour à venir est toujours refusé. Le jour par défaut des routes est le jour de Paris (plus UTC). |
| 2 | RR-02, RR-09 : dispense posée ou annulée par la famille pour **n'importe quel jour**, motif libre (santé possible) dans l'événement | Une famille ne pose ni n'annule de dispense pour un **jour passé** ni **après 9 h 30 le jour même** (heure limite par défaut, réglage S-4003 au lot R1) ; horizon de 92 jours ; le personnel a 7 jours en arrière. Le motif est une **cause codée** (`absence_annoncee`, `sortie_scolaire`, `voyage`, `stage`, `panier_fourni`, `rendez_vous`, `autre`) ; le champ libre `motif` de l'API est **ignoré**, un déclencheur impose `motif = cause` à l'écriture, l'événement ne porte que la cause. |
| 3 | RR-03 : badge dupliqué, aucun contrôle du statut | Le badge est résolu par l'**identifiant actif** du système `BADGE` (socle 2) ; un badge qui porte une **contestation ouverte** n'ouvre rien (« badge contesté : le faire vérifier au secrétariat ») ; un élève **sorti** (ou pas encore entré) au jour du passage est refusé. |
| 3, 5 | RR-07 : numéro de badge brut en base et dans l'événement ; passage ni annulable ni corrigeable | Colonne `badge_lu` devenue `badge_empreinte` (`h1:` + SHA-256 de « établissement : badge en minuscules », lignes existantes converties en base) ; **ni numéro ni empreinte** dans l'événement ni dans l'API. `POST /repas/passages/{id}/annuler` : **fait correctif** (cause codée, auteur, instant), droit de gestion du repas ; un passage ne se supprime ni ne se modifie jamais (déclencheur). |
| 4 | RR-04 : aucune consigne alimentaire au passage | Le scan rend `consignes` : codes et libellés du catalogue du socle 34, audience « restauration », **sans source ni diagnostic** ; **lecture journalisée** (`ent_repas_consigne_lecture`, ajout seul) et pas de lecture sans trace ; module santé désactivé : état `sante_desactivee` (« la liste de l'infirmerie fait foi »), **aucune saisie de remplacement** ; lecture impossible : état `indisponibles`. `GET /repas/consignes` : liste du jour, même règle. |
| 6 | RR-08 : pas de FK composite, `actor_user_id TEXT` | Clé `(etablissement_id, id)` sur les services ; FK composites passage, grille et dispense vers l'élève et le service ; `actor_user_id` en UUID. |
| 7 | RR-06 : grilles qui se chevauchent | Contrainte d'**exclusion** (même élève, même service, périodes qui se recouvrent) ; la migration résorbe les chevauchements existants (début égal : union des jours ; sinon la plus ancienne est close la veille) ; poser une grille **ferme la précédente**, remplace celle du même jour, refuse de s'insérer avant une grille existante. |
| 8 | RR-05 : identifiant d'événement du menu ≠ identifiant en base | L'événement `repas.menu` porte l'identifiant réel de la ligne. |
| 10 | Tests | Voir ci-dessous. |

## Choix par défaut (D-069), à relire

1. **Heure limite** : 9 h 30 le jour même, constante (`HEURE_LIMITE_DEFAUT`) ; devient un réglage par service au lot R1 (S-4003).
2. **Délai a posteriori** : 7 jours (passages et dispenses du personnel).
3. **Chevauchement de grilles de même début** : les jours se **fusionnent** (ce que `grille_couvre_jour` lisait déjà), pour ne rien changer aux volumes facturés.
4. **Texte libre hérité** des dispenses (`motif`) : **conservé en base**, plus écrit ni lu ni diffusé ; retrait à la migration 2819 sur décision et sauvegarde vérifiée (comme prévu par la conception).
5. **Badge contesté** : refusé dès qu'une contestation est ouverte sur la valeur, même si un porteur actif existe (la carte peut être un double).

## Reste du lot R0 (non fait ici, repris au lot suivant)

- **Fermeture du service au calendrier** (refus d'un passage un jour fermé, point 1) : dépend du calendrier du socle 5 branché au droit au repas (R1, non-repas automatiques).
- **Réaction à `eleve.regime_changed`** (point 7) : ferme ou ouvre l'inscription ; relève du droit au repas (R1, R-RS2).
- **Section « repas » du dossier** réduite à « demi-pensionnaire : oui / non » pour professeur, infirmerie, psychologue (point 9) : à faire avec la refonte de la section au lot R1.
- Retrait de `ent_menu_cantine.notes` libres et des colonnes héritées : migration 2819.

## Tests

- `domain-eleve` `repas_r0` (10) : jour de Paris (minuit, été, hiver), heure limite exclusive, horizon, délai a posteriori, empreinte stable et salée, causes codées.
- `ent-db` `tests_restauration_r0` (7, base locale) : passage (jour futur, passé sans cause, a posteriori par la vie scolaire refusé, délai, empreinte en base, événement sans badge) ; badge contesté, inconnu, vide, élève sorti ; annulation motivée, double annulation (409), suppression et réécriture refusées par la base ; dispense (jour passé, heure limite, cause codée, texte libre neutralisé, événement sans motif, annulation famille / personnel) ; grilles sans chevauchement (fermeture, remplacement, conflit, contrainte d'exclusion) ; FK composites et format d'empreinte ; consignes (bandeau santé désactivée, consigne codée sans source, journal en ajout seul, droits) ; identifiant d'événement du menu.
- Adaptés : graine du labo (passages d'un jour passé a posteriori, dispense à cause codée), scénario `ent-lab` (instant simulé injectable : les règles de jour s'appliquent à la date du scénario), liste RLS (`ent_repas_consigne_lecture`), registre des données.

## Compteurs (règle 28)

Tables avec RLS **+ 1** (`ent_repas_consigne_lecture`), registre des données **+ 1**, liste de `migrate.rs` **+ 3** (2800 à 2802, en fin de tableau, règle 38), `Action::TOUTES` inchangé (aucun droit nouveau : `repas.gerer` et `repas.scanner` existants).
