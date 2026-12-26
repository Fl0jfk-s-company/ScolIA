# Socle 23, lot B8a — orientation : destinations et campagnes (livraison, première tranche)

**Fait (2026-12-07)** — migration `2468_orientation_b8a_campagnes`, types `ent-types::orientation`, service `ent-db::orientation_b8a`, 2 droits (`orientation.campagnes_gerer`, `orientation.suivre`), 5 événements (`orientation.destinations_maj`, `.campagne_creee`, `.campagne_activee`, `.etape_ajustee`, `.campagne_archivee` : identifiants et codes seulement), nouvel agrégat `Orientation`. Reprise du module Next.js M10 (NXF-01 à NXF-03) côté Rust, sans toucher au code Next.js.

| Spec | Réalisation | Test |
|---|---|---|
| BUL-103 / BUL-302 catalogue des destinations (niveau, voie, série, formation, maintien, autre), code unique, archivage et rétablissement | `creer_destination_a`, `modifier_destination_a`, `lister_destinations_a` | `destinations_du_catalogue` |
| BUL-300 créer une campagne par niveau (mode « famille d'abord » ou « conseil d'abord »), destinations proposées dont une par défaut | `creer_campagne_a` : une campagne vivante par année et niveau, destinations vivantes, sans doublon | `campagne_creee_avec_ses_refus` |
| BUL-301 étapes datées, dans l'ordre du circuit du mode (§9.2) ; la proposition précède la demande définitive en « conseil d'abord » | `ordonner_etapes` : étape « décision » obligatoire, ouvertures qui ne reculent jamais, rang 1 à 7 stable | idem |
| BUL-303 copier la campagne de l'an passé | `copier_campagne_a` : dates décalées de l'écart entre les deux années, destinations archivées écartées | `copie_vers_l_annee_suivante` |
| BUL-308 (en partie) voir et lister les campagnes | `voir_campagne_a`, `lister_campagnes_a` (droit `orientation.suivre` ou `campagnes_gerer`) | `campagne_creee_avec_ses_refus` |
| machine d'états en base : `brouillon → active ⇄ gelee → close → archivee`, `brouillon → archivee` ; structure figée hors brouillon ; dates décalées encore en active ; close et archivée verrouillées ; journal des transitions en ajout seul | déclencheurs `orn_campagne_garde`, `orn_structure_garde`, `orn_campagne_naissance` ; `activer_campagne_a`, `abandonner_campagne_a`, `ajuster_etape_a` | `campagne_active_figee_et_journalisee` |

**Droits (modèle par défaut)** : gérer = administration, direction, secrétariat (`Administratif`) ; suivre = les mêmes plus le CPE. Le professeur principal suivra les procédures de sa classe au lot B8b (il faut les procédures).

**Écarts avec le §21** : `libelle` et `version` ajoutés à la campagne ; table `orn_campagne_transition` (journal) ajoutée ; l'état `gelee` est permis par la base mais le **gel** (refus s'il reste des conflits non résolus, liste nominative des bloquées, BUL-309/310) et la **clôture** (récapitulatif, export des non traitées, BUL-312) arrivent avec les procédures (B8b), puisqu'ils les lisent.

**Hors tranche** : procédures par élève et génération (BUL-305, rapport créées/ignorées/erreurs), ouverture d'une étape avec avis aux titulaires (BUL-306), relance (BUL-307), dépôt des vœux, confirmation, conflit, accord tacite, avis de l'élève (B8b) ; avis provisoire, proposition, décision, entretien, acceptation, avenant, spécialités, documents (B8c) ; appel et commission (B9) ; routes HTTP et écrans ; notifications (socle 8) ; offre du socle 5 (`offre_id` reste vide).

**Limites connues** : une campagne active n'a pas de geste d'annulation (elle se clôt, après le gel) ; aucun contrôle que les dates des étapes soient cohérentes avec les dates des conseils (BUL-105) tant que les procédures ne sont pas branchées ; l'écart de dates d'une copie est celui des débuts d'année scolaire, sans correction des jours fériés.

**Dépendances** : B4 (PR 389) pour la branche empilée ; fonctionnellement indépendant de B0 et de B5.
