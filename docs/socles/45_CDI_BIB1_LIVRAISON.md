# Socle 45 (CDI), lots BIB0–BIB1 : paramètres, catalogue et exemplaires (livraison, première tranche)

**Date :** 2026-12-05. **Branche :** `claude/project-thread-5xxthl`. **Conception :** `docs/socles/45_CDI.md` §8, §9, §19.1–19.3, §25, §27 (reprise de la branche `ent-socle-45-46-conception`, non encore versée dans `ENT`). **Migrations :** 2900, 2901 (plage 2900–2919). `MIGRATION_TAG` inchangé. Aucun écran dans cette tranche.

Le CDI n'existait nulle part (ni Rust, ni Next.js) : il n'y a pas de lot 0 de correctifs. Cette tranche pose le **fonds** : ce que le documentaliste décrit (notices) et ce qu'il possède (exemplaires), avec l'historique de chaque exemplaire. Le prêt (BIB2) vient ensuite sur le même moteur d'exemplaires, que le socle 44 réutilise (Q-CDI2).

## Ce qui change

| Élément | Livré |
|---|---|
| Logique pure (`domain-eleve::cdi`) | ISBN-10/13 et ISSN validés (clé de contrôle) et ramenés à une forme unique ; titre normalisé (sans accent, sans article) ; codes fermés (natures, rôles, niveaux, états, statuts, devenirs) ; transitions de statut permises à la main ; code-barres `CDI` + 8 chiffres + clé, code saisi sans le préfixe `CDI`. 8 tests. |
| Paramètres et lieux (CDI-100 à 102) | module actif ou non, mode `sigb` / `passerelle`, déliement des prêts ≤ 120 jours (R-CDI2), catalogue public refusé sur un module inactif, verrou optimiste ; localisations (nom unique, désactivables, rattachables à un site ou une salle). |
| Catalogue (CDI-114 à 125) | notices avec auteurs (rôle) et sujets ; autorités et sujets retrouvés avant création (pas de doublon « Hugo »/« HUGO ») ; séries ; **CCD-16** : un ISBN = une notice active (saisi avec tirets, en ISBN-10 ou en ISBN-13), doublon probable (titre + premier auteur + tome) refusé tant qu'il n'est pas confirmé ; modification à verrou optimiste ; retrait sans `DELETE`, refusé s'il reste des exemplaires en inventaire ; recherche tolérante (titre, auteur, ISBN, cote). |
| Exemplaires (CDI-131 à 135, 141, 144) | création de 1 à 200 exemplaires (codes du compteur de l'établissement, jamais réutilisés) ou d'un exemplaire à code saisi (don, ancien SIGB) ; lecture au scanner par code ; localisation, état, cote ; statuts `exclu_pret`, `en_reparation`, `perdu` (motif exigé), `disponible` ; **R-CDI9** : `en_pret` et `reserve` ne se posent pas à la main ; désherbage avec motif et devenir (sortie d'inventaire datée, l'exemplaire ne bouge plus) ; chaque changement écrit un fait en ajout seul (avant, après, acteur, motif). |
| Droits | `cdi.lire` (direction, administration, vie scolaire, enseignants, accueil, personnel), `cdi.parametrer`, `cdi.cataloguer`, `cdi.exemplaires` (direction et admin par défaut ; le modèle de rôle « Documentaliste » les reçoit par attribution dans l'établissement, D-017). |
| API | `GET/PUT /cdi/parametres`, `GET/POST /cdi/localisations`, `/cdi/autorites`, `/cdi/sujets`, `/cdi/series`, `GET/POST /cdi/notices`, `GET/PUT /cdi/notices/{id}`, `POST /cdi/notices/{id}/retrait`, `GET /cdi/notices/{id}/exemplaires`, `POST /cdi/exemplaires`, `GET /cdi/exemplaires/par-code/{code}`, `PUT /cdi/exemplaires/{id}`, `POST …/statut`, `POST …/retrait`, `GET …/faits`. Réponses sans cache. |

## Choix par défaut, à relire

1. **Codes fermés en `CHECK`** et non en tables `ref_cdi_*` : la liste vit dans `domain-eleve::cdi`, un seul endroit à tenir à jour, aucune table globale de plus au registre (écart avec le §25, sans effet sur les données).
2. **Droits du documentaliste** : aucun droit de catalogage par défaut pour un enseignant (la fonction `documentaliste` est un enseignant au socle 6) ; l'établissement attribue le modèle de rôle. À brancher sur le modèle « Documentaliste » du §21.1 quand le socle 6 le propose.
3. **Pas d'événements de l'outbox** (`cdi.notice_creee`, `cdi.exemplaire_cree`…) dans cette tranche : aucun consommateur n'existe encore ; ils arrivent avec BIB3 (notifications, tuiles du 29).
4. **Retrait d'une notice** : seulement sans exemplaire en inventaire (CDI-118) ; la fusion de deux notices (CDI-117) et d'autorités n'est pas encore faite.

## Reste de BIB0–BIB1 (non fait ici)

Catégories d'emprunteurs et règles de prêt (CDI-103, BIB0 suite, migration 2902), étiquettes et trames (CDI-110, CDI-132), scan d'ISBN vers une source de notices (CDI-113, CDI-114), fusion de notices et d'autorités (CDI-117, CDI-119), couverture (objet E5, CDI-124), écrans web du catalogue.

## Tests

- `domain-eleve::cdi` (8) : ISBN-10/13, ISSN, normalisation, codes fermés, transitions de statut, code-barres et clé.
- `ent-db::cdi` (2, sans base) : validation d'une saisie de notice.
- `ent-db::tests_cdi_bib1` (3, base locale, feature `labo`) : droits et isolation, paramètres et verrou ; notices (doublons, ISBN, verrou, recherche, pas de suppression) ; exemplaires (compteur, code saisi, statuts, faits, désherbage, libération de l'ISBN d'une notice retirée).
