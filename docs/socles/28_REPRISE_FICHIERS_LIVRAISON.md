# Reprise d'un ancien logiciel par fichier tableur (paquet RP, livraison)

**Statut :** implémenté et testé en local sur des données inventées. **Jamais essayé sur un export réel** : aucun
format de Charlemagne, École Directe ou Pronote n'est supposé. Écran : `/web/imports/reprise` (web seulement, tâche de
secrétariat). Droit unique : `imports.appliquer`. Porte « données réelles » (mise en service) respectée.

## Parcours
1. Choisir le type de données et le logiciel d'origine, déposer un CSV (`;`, tabulation ou `,` ; UTF-8 ou Windows).
2. Associer les colonnes (proposées d'après les titres, mémorisées par établissement), traduire des valeurs.
3. Essai à blanc : lignes prêtes, écarts motivés (téléchargeables), doublons, totaux par mois.
4. Reprendre, puis au besoin annuler d'un bloc (les lignes sont effacées, le lot reste comme trace).

## Ce qui est repris
| Type | Destination |
|---|---|
| Élèves et responsables | import existant (`scolia_eleves_v1`) : aperçu puis validation |
| Personnels | import existant des personnels : aperçu puis création |
| Absences et retards, bulletins (moyennes, appréciations), compétences, repas et badges, internat, périscolaire et transports, voyages passés, absences du personnel, agenda passé | **historique consultable** (`ent_repf_ligne`), séparé des données vivantes |

L'historique ne déclenche ni avis aux familles, ni relance, ni facturation, et n'entre dans aucun calcul (moyennes,
assiduité, finances). Pour les absences, l'écran compare le fichier avec l'appel fait dans ScolIA (année en double).

## Lots du paquet RP : état
| Lot | État |
|---|---|
| 28 MS5, MS11 | **partiel** : adaptateur configurable et essai à blanc ; pas d'adaptateur propre à un format (aucun export), pas d'orchestration SIECLE ni de modèles téléchargeables |
| 12 AS15 | **partiel** : historique et comparaison par jour ; les absences reprises n'entrent pas dans les décomptes d'assiduité ; pas d'import quotidien automatique |
| 23 B14, 22 C12, 40 R11, 41 I11, 43 PS11, 15 A10 | **partiel** : historique consultable ; pas d'archive PDF par fiche, pas de fusion des deux modèles de compétences (C12), pas de badges actifs |
| 19 AG11, 42 V0 | **partiel** : événements et voyages **passés** en historique ; écran `/web/voyages/reprise` des routes `/voyages/reprise/*` **fait** (envoi de l'export, écarts, rapprochement, porteur, pièces, bascule) ; l'export réel reste à fournir |
| 13 D13 | déjà dans ENT (`/web/discipline/sanctions-enregistrees`) |
| 7 D8 | dépôt des anciens PDF : « Classer des scans » (`/web/documents/classement`) déjà dans ENT ; la bascule des anciens PDF produits à la main reste à faire |
| 28 MS4 | **inchangé** : bascule et écran de la chaîne `ent-reprise` à faire avec un export |
| 36 SO12 | **fait** (suivi social) : écran du psychologue et procès-verbal, voir `36_SUIVI_SOCIAL_SO12_LIVRAISON.md` ; à confirmer sur l'export réel |

## Limites
- 8 Mo et 50 000 lignes par fichier ; le classeur `.xlsx` doit être enregistré en CSV.
- Consultation de l'historique réservée à `imports.appliquer` (pas encore dans la fiche élève).
