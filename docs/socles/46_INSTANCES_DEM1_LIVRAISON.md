# Socle 46, lot DEM1 : élection des délégués de classe (livraison)

**Date :** 2026-12-05. **Branche :** `claude/project-thread-w1hzzi`, empilé sur DEM0. **Conception :** `46_INSTANCES.md` §9, §20.3 (IVD-147 à IVD-157), R-IVD10, R-IVD16, CIV-34. **Migration :** 2922 (plage 2920–2939). `MIGRATION_TAG` inchangé.

## Ce qui change

| Élément | Livré |
|---|---|
| Calcul pur (`elections_dem1::calcul`) | Scrutin uninominal à deux tours, déterministe, expliqué pas à pas, 8 jeux d'or : majorité absolue au premier tour (la moitié exacte ne suffit pas), second tour à la majorité relative, titulaires puis suppléants dans l'ordre des voix, égalité départagée par l'âge (le plus jeune), puis par **tirage au sort**, candidat unique (CIV-34), carence. Tirage rejouable : SHA-256 de graine, scrutin et candidat. |
| Scrutin (2922) | Un scrutin par classe, instance (assemblée des délégués) et tour. États : ouvert, clos, saisi, écart, tirage requis, calculé, second tour, proclamé. Candidats = élèves de la classe à la date du scrutin (représentés par leur `ent_personne`, créée au besoin). |
| Double saisie (R-IVD10) | Deux saisies (inscrits, votants, blancs, nuls, voix par candidat) par **deux personnes différentes** ; somme des voix = exprimés ; un écart bloque le calcul ; on ne remplace que sa propre saisie. |
| Second tour (IVD-151) | Reprend les candidats non élus ; sièges restants. |
| Proclamation (IVD-156, 157) | Crée les sièges de la classe dans l'assemblée (y compris vacants) et un mandat par élu (`fondement = election`, lien vers le scrutin). Tour 1 gagné puis tour 2, rangs cohérents. |
| Port | `instances_delegues(classe, date)` (titulaires puis suppléants) pour le socle 23 ; `GET /classes/{id}/delegues`. |
| Droits | `elections.organiser` (direction, CPE, admin), `elections.bureau` (+ secrétariat), lecture : `instances.lire`. |
| API | `POST /scrutins`, `GET /scrutins/{id}`, `/candidats`, `/candidats/{c}/retrait`, `/cloture`, `/saisies/{1,2}`, `/calcul`, `/tirage`, `/second-tour`, `/proclamation`. |

## Choix par défaut, à relire

1. **Hypothèse [H]** : un bulletin porte un seul nom ; au premier tour un seul élu possible (majorité absolue), les autres sièges au second tour. À confirmer avec la pratique réelle des établissements (Q-IVD).
2. **Égalité** : « le plus jeune » est une pratique [NV] ; à âge égal ou inconnu, tirage au sort.
3. **Candidatures** déposées par la vie scolaire au nom de l'élève ; la candidature personnelle de l'élève et le PP (professeur principal) viennent plus tard (le PP n'a pas de droit de bureau ici).
4. **Mandat** : début à la date de proclamation, sans fin prévue (renouvelé chaque année par l'assemblée de l'année).

## Reste à faire

PV d'élection généré et signé (IVD-154, 155), clôture automatique à l'heure du calendrier, campagne et assistant du PP, élèves au CA (DEM4), lecture au 23, écrans.

## Tests

`ent-db` : 8 jeux d'or sans base ; `tests_elections_dem1` (2, base locale) : parcours complet à deux tours avec écart de saisie, tirage, proclamation et port des délégués ; candidat unique et carence.

## Compteurs

Tables avec RLS **+ 6**, registre des données **+ 6**, `Action::TOUTES` 332 devient 334, sources de routes **+ 1**, liste de `migrate.rs` **+ 1**.
