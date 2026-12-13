# Socle 49 (paie) — livraison de la recette parallèle : RH5 et RH22 (serveur, routes, web)

Module complet en une PR : migration 2998, fonctions `ent-db`, routes HTTP, écran web. Pas d'écran mobile : tâche d'administration, elle reste sur le web (D-003).

## But

Avant tout bulletin réel, comparer le calcul de ScolIA au résultat d'un logiciel de paie reconnu pour le même mois, au centime, et garder la trace de chaque écart et de son explication. Reprendre aussi les cumuls de l'année précédente pour un démarrage en cours d'année.

## Critères (fonction pure `domain-eleve::paie_rh::comparer_bulletins`)

- **K-RH1** : net à payer identique au centime.
- **K-RH2** : chaque ligne (base, part salarié, part patronale) à 1 centime de tolérance ; une rubrique présente d'un seul côté est un écart.
- **K-RH3** : brut, net social, net imposable et PAS identiques.
- Hors critères : bulletin de ScolIA sans bulletin de référence (`manquant_officiel`), matricule de référence inconnu (`quarantaine`, jamais rapproché au hasard).

## Serveur (`ent-db/src/paie_rh22.rs`, migration 2998)

- Tables `ent_paie_comparaison`, `ent_paie_officiel_bulletin`, `ent_paie_officiel_ligne` (ajout seul), `ent_paie_ecart`, toutes sous RLS ; aucun JSON ni tableau ; montants en centimes.
- Une seule comparaison ouverte par calcul ; un écart n'est jamais supprimé et reçoit **une seule** explication (10 à 500 caractères) ; la clôture est refusée tant qu'un écart est ouvert, rejouable sans effet.
- Reprise des cumuls : refusée pour un salarié dont un bulletin validé existe dans l'année ; rejouable.
- Droits existants réutilisés (aucune nouvelle action) : import et reprise `paie.calculer`, explication et clôture `paie.valider`, lecture `paie.bulletins.lire`. Journal : gestes `officiel_importe`, `ecart_explique`, `comparaison_close`, `cumuls_repris`.
- Compteurs (MIGRATIONS.md) : +4 tables avec RLS, registre des données +4, aucune action nouvelle.

## Routes (`ent-api/src/paie_rh22.rs`, `no-store`)

`GET` et `POST /paie/calculs/{id}/comparaisons`, `GET /paie/comparaisons/{id}`, `POST /paie/comparaisons/{id}/cloture`, `POST /paie/ecarts/{id}/explication`, `POST /paie/cumuls/reprise`.

## Web (`/web/paie/recette`)

Choix du calcul, import par collage d'un fichier simple (lignes `B;` et `L;`, euros), tableau K-RH1 à K-RH3, liste des écarts, explication, clôture, reprise des cumuls. Lecture du fichier par fonction pure testée (messages « ligne N : … »).

## État

- **Implémenté** : serveur, routes, web.
- **Testé** : fonction de comparaison (`domain-eleve`), lecture de fichier (web), tests `ent-db` et HTTP en base de labo (écrits ; exécutés par la CI, pas en local : mémoire insuffisante pour lier le binaire).
- **Non fait** : adaptateurs de format d'éditeurs (la conversion des codes de rubrique de l'éditeur vers ceux de ScolIA est à fournir par fichier) ; vérification en navigateur.
- **Non validé** : aucune recette réelle n'a été passée ; prêt pilote seulement après comparaison sur un mois réel par la paie.

## Paramètres réglementaires du temps de travail (migration 2999)

Les majorations ne sont pas codées en dur : elles sont au référentiel daté, sourcé, à double validation (RH11).

| Code | Clé | Valeur | Source | Statut |
|---|---|---|---|---|
| `majoration_hs` | `tranche_1` | 25 % | L3121-36 (8 premières heures, 36e à 43e) | légal |
| `majoration_hs` | `tranche_2` | 50 % | L3121-36 (au-delà) | légal |
| `majoration_hs_plancher_accord` | | 10 % | L3121-33 (taux minimal d'un accord) | légal |
| `majoration_hc` | `tranche_1` | 10 % | L3123-28, L3123-29 | légal |
| `majoration_hc` | `tranche_2` | 25 % | L3123-28, L3123-29 | légal |
| `plafond_hc_legal` | | 10 % de la durée contractuelle | L3123-28 | légal |
| `plafond_hc_accord` | | un tiers | L3123-20 (accord de branche étendu) | **à confirmer** |
| `duree_legale_hebdo` | | 35 h | L3121-27 | légal |
| `heures_temps_plein_mensuelles` | | 151,67 h | L3121-27 (35 × 52 / 12) | légal |
| `contingent_heures_sup` | | 220 h | D3121-24 (à défaut d'accord) | légal supplétif, à confirmer si accord |
| `ccn_majoration_hs` (tranches 1 et 2), `ccn_contingent_heures_sup` | | valeurs légales | convention EPNL (idcc 3218) | **À CONFIRMER** |

Sans valeur : `ccn_majoration_nuit`, `ccn_majoration_dimanche`, `ccn_majoration_ferie` (aucune valeur légale ; à saisir d'après la convention). SMIC, plafond de la Sécurité sociale et taux de cotisations ne sont pas déposés ici : valeurs annuelles à saisir à part.

Statut : implémenté (migration, catalogue, test de cohérence). **Non appliqué** : toutes les valeurs attendent la validation d'une autre personne, et le moteur ne lit pas encore ces codes (la majoration vient aujourd'hui de la variable). Les relier au calcul est le lot RH12c.
