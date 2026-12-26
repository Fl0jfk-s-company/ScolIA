# Socle 46 : écrans web et lecture mobile des instances et de l'élection des délégués (livraison)

**Date :** 2026-12-13. **Branche :** `claude/project-thread-kngxet`, empilée sur DEM0 et DEM1 (PR 328, branche `claude/project-thread-w1hzzi`). **Conception :** `46_INSTANCES.md` §21 (écrans « Tableau des instances », « Instance », « Campagne délégués », « Scrutin »), §20.1, §20.3. **Migration :** aucune.

DEM0 et DEM1 n'avaient aucun écran. Ce lot les rend utilisables de bout en bout : serveur (deux lectures), web (quatre écrans) et mobile (lecture, Android et iOS).

## Ce qui change

| Élément | Livré |
|---|---|
| Serveur | `GET /scrutins?instance=` : la campagne des délégués (un scrutin par classe et par tour, libellé de la classe, nombre de candidats non retirés), droit `instances.lire`. `GET /instances/annee-courante` : année courante (point d'entrée des écrans), même droit. |
| Web, `/web/instances` | Instances de l'année avec leur type, création d'une instance (type réglementaire ou libre), « Mes mandats ». Le serveur juge `instances.gerer`. |
| Web, `/web/instances/:id` | Composition à une date choisie : sièges, occupants (nom et prénom, jamais de coordonnées), vacances par collège, composition complète ou incomplète. |
| Web, `/web/elections/delegues` | Grille des classes (tour, date, candidats, état) et ouverture du scrutin d'une classe. |
| Web, `/web/elections/delegues/:id` | Candidats (dépôt par recherche d'élève), clôture, **double saisie** (formulaire par candidat, saisie 1 ou 2), calcul, tirage au sort avec graine annoncée, proclamation, résultats et explication pas à pas du calcul. |
| Navigation web | Entrée « Instances » pour qui a `instances.lire`. |
| Mobile (Android et iOS) | Module « Instances » (ordre 197), lecture seule : mes mandats, instances de l'année, état de leur composition. Visible du personnel avec `instances.lire`. Contrat : `contrat/mobile/routes.d/instances.txt` et fixtures `contrat/mobile/instances/`. Saisies, scrutins et créations restent sur le web (D-003). |

## Choix par défaut, à relire

1. **Mobile en lecture seule** : une élection se mène au bureau de vote, sur le web ; l'appli ne montre que ce que l'élu ou le personnel consulte (D-003).
2. **Module mobile réservé au personnel** : un délégué élève ou un parent élu n'a pas encore d'écran « mes mandats » (le serveur le permet déjà : `GET /mandats/mes` ne demande aucun droit). À ouvrir avec le portail élu (DEM7).
3. **Choix de l'élève et de la classe** : par la recherche d'élève et la liste des classes existantes, pas par identifiant saisi.
4. **Aucune nouvelle table, aucune nouvelle action** : compteurs inchangés (tables avec RLS, registre des données, `Action::TOUTES`, liste de `migrate.rs`).

## Reste à faire (lots DEM suivants)

Corps électoraux et listes électorales (DEM2), élections au CA (DEM3), séances et délibérations (DEM5), PV d'élection généré et signé (IVD-154, 155), espace élu.

## Tests

`ent-db` `tests_elections_dem1` : la campagne liste les deux tours d'une classe dans l'ordre avec son libellé, vide pour une instance inconnue, refusée aux familles. `tests_instances_dem0` : l'année courante est lisible du personnel, refusée aux familles. `ent-web-api` : décodage de la campagne à plat, libellés. `ent-web-app` : saisies de dates et d'entiers, accords des collèges, tons des états. Android `InstancesTest` et iOS `InstancesTests` : décodage des fixtures, chemins appelés, règle de visibilité.
