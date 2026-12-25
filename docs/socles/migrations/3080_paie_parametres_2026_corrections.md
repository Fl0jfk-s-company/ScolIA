# 3080 — Paie : compléments et corrections des valeurs 2026

`3080_paie_parametres_2026_corrections.sql` : 18 lignes au référentiel `ent_paie_parametre`, à l'état « saisi » (aucune appliquée sans validation
par une autre personne). Additive et rejouable, aucune table nouvelle. SMIC au 01/06 (12,31) et au 01/12/2026 (12,51), SMIC gelé de la réduction
générale (`rgdu_smic_horaire`), paramètres RGDU dont `rgdu_at_mp_max`, CSA, plafond horaire, franchise de stage, seuil d'apprenti, réduction et
exonération des heures supplémentaires, seuils et abattement 2026 de la taxe sur les salaires. Les sources sont sur chaque ligne.

Reste à faire côté `ent-db` : ajouter `rgdu_smic_horaire` (centimes) et `rgdu_at_mp_max` (millionièmes) à `CATALOGUE_NATIONAL` (`paie_rh11.rs`).
La franchise et la décote de la taxe sur les salaires (1 200 et 2 040 euros) ne sont pas semées : elles demandent deux codes au catalogue et
l'appel de `taxes::taxe_salaires_avec_franchise`.
