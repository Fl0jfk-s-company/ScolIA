# Socle 42 « Sorties et voyages » — lot V14a « inscription des familles » : livraison

Branche `claude/voyages-v14a` (empilée sur V11a). Conception : `docs/socles/42_SORTIES_VOYAGES.md` §9.1, VOY-141, VOY-144, CV-19, CV-20.

**Statut : implémenté ; compilation vérifiée en local, tests de base exécutés par la CI uniquement** ; non validé par Florian, non prêt pilote.

## 1. Livré

- **Ouvrir l'inscription** (`POST /voyages/{id}/inscription`, organisateur) : sortie **facultative**, `ouverte`, avec des places ; critère `date` ou `pedagogique` (libellé déclaré obligatoire). `GET /voyages/{id}/inscription` : places, occupées, candidats, liste d'attente.
- **Candidater** (`POST /voyages/{id}/inscription/candidature`, famille : titulaire de l'autorité parentale, ou élève avec son compte) : un élève, une candidature ; élève scolarisé à la date de la sortie ; retrait (`…/candidature/{eleve}/retrait`) avant l'attribution, reprise possible (la candidature passe en fin de file). `GET /voyages-inscriptions-ouvertes` : les sorties ouvertes aux candidatures de la famille.
- **Fermer** les candidatures, **classer** (critère pédagogique : les non classés passent après, par date), **tirer au sort** (`…/tirage`) : proposé, la **graine et l'ordre sont conservés** (ajout seul), **rejouable** (`…/tirage/{tid}/verification` : l'ordre est recalculé depuis la graine, CV-20), jamais fait par l'IA.
- **Attribuer** (`…/attribution`, mode `date`, `pedagogique` ou `tirage`) : les places libres (places − participants déjà inscrits) vont aux premiers, qui deviennent `inscrit` (la part est calculée, V2a) ; les autres passent en `liste_attente` avec un rang.
- **Promouvoir le suivant** (`…/promotion`, CV-19) quand une place se libère (désistement).
- Rien n'est envoyé aux familles (R-SV3) ; les traces portent des nombres, jamais un nom.

## 2. Reste de V14 (non fait)

Proposition automatique à la famille suivante avec délai de réponse (socle 19) ; avis de résultat aux familles ; critères d'éligibilité (classe, niveau) pour restreindre les candidats ; écrans.

## 3. Compteurs

`Action::TOUTES` inchangé. Tables avec RLS : base ENT **+ 3** (`ent_sortie_inscription`, `ent_sortie_candidature`, `ent_sortie_tirage`). Aucun fichier de routes ajouté. `MIGRATION_TAG` inchangé (738 < 6429). Migration 738 en fin de tableau (règle 38).

## 4. Tests

`tests_voyages_v14.rs` : par date (ouverture, doublons, tiers refusé, retrait et reprise, fermeture, attribution refusée avant fermeture et au mauvais critère, retenus et liste d'attente, promotion), tirage (avant fermeture, graine trop courte, même graine → même ordre, vérification, ajout seul, attribution suivant l'ordre), classement pédagogique (doublon, inconnu, rangs de la liste d'attente).
