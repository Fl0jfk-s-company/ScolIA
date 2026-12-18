# Socle 49 (paie) — livraison du lot RH6a : calcul des échéances légales

Nouveau crate pur **`ent-rust/crates/ent-rh-echeances`** (dépend de `ent-dsn` pour les dates). 4 tests. Aucune migration, aucune horloge (la date du jour est un argument), aucune donnée de santé.

Calculs : DPAE (veille de l'embauche), fin de période d'essai (renouvellement compris), fin de CDD, visite d'information et de prévention (3 mois, 2 pour l'apprenti), entretien de parcours (12 mois après l'embauche puis tous les 4 ans), bilan à 8 ans, titre de séjour, signalement DSN (J+5), DSN mensuelle (5 ou 15, jour ouvrable). `niveau` (dépassée, aujourd'hui, proche selon un préavis par nature, lointaine) et `tableau` (RHP-199 : trié, dépassées d'abord, filtré par horizon). Ajout de `Date::ajouter_mois` (fin de mois ramenée) dans `ent-dsn`.

Limites : durées et délais [NV], à faire valider par le juriste (Q-RH5) ; la persistance (`ent_rh_echeance`), les tâches et les écrans restent à faire. Cette PR contient les commits de la PR 436 (dont elle dépend) tant que celle-ci n'est pas versée.
