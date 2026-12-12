# Socle 49 (paie) — livraison du lot RH13a : mécanisme du maintien de salaire

Nouveau crate pur **`ent-rust/crates/ent-paie-maintien`**, sans dépendance, 7 tests. **Aucune valeur réglementaire dans le code** (R-RH53) : franchise, taux plein et réduit, durées par palier d'ancienneté sont une `Regle` lue dans le référentiel de RH11.

`calculer(règle, arrêt du mois)` compte les jours d'arrêt un à un (franchise depuis le début de l'arrêt, y compris à cheval sur deux mois), consomme les jours indemnisables de la période de référence (plein tarif puis tarif réduit, selon le palier d'ancienneté atteint), puis rend la retenue d'absence, le maintien brut, les IJSS perçues par l'employeur à déduire (subrogation) et le complément (jamais négatif). Entiers seulement, arrondi demi vers l'extérieur, rejouable.

Limites : les valeurs des tests sont des valeurs d'essai sans valeur juridique ; la justesse des paliers de la CCN EPNL et de la loi reste à valider (K-RH10, Q-RH5) et à saisir au référentiel. Hors lot : temps partiel thérapeutique, prévoyance, calcul de l'ancienneté et de la période glissante, branchement au moteur de RH12 (retenue et maintien en entrées du bulletin), persistance.
