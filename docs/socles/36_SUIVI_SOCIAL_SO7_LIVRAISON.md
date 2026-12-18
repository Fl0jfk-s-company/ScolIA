# Socle 36, lot SO7 : cellule de veille et GPDS (livraison)

Conception : `36_SUIVI_SOCIAL.md` §10.7 et §14.7 (SOC-210 à SOC-220) ; R-SOC4 ; Q-SOC13. Niveau 1 : **toute opération exige l'attestation du DPO** et l'appartenance au cercle « veille ».

## Livré (serveur, web)
| Point | Contenu |
|---|---|
| Migration 2728 | `ent_sui_veille_situation`, `_cloture`, `_referent`, `_action`, `_reunion`, `_reunion_point`, `_famille` ; RLS ; ajout seul ; une colonne de fin posée une fois (action faite, réunion tenue, opposition) |
| Droits | `suivi.veille.inscrire`, `suivi.veille.lire` (direction, CPE, psychologue, infirmerie ; le serveur exige en plus d'être membre du cercle) |
| Tout codé | motif (liste blanche, aucun code de vigilance psychique), action, décision de réunion, motif de clôture : **aucun texte libre** (R-SOC4) |
| Situation | une seule vivante par élève ; référent membre de la cellule, redésignable ; clôture codée, une fois ; réinscription possible ensuite |
| Actions | code, responsable (membre), échéance ; faite une fois ; retards visibles au tableau |
| Réunion | ordre du jour, décision codée par situation, relevé figé une fois la réunion tenue |
| Famille | information d'un titulaire à autorité parentale active, opposition enregistrée une fois |
| Web | `/web/suivi/veille` : tableau, inscription, clôture codée |

## Hors du lot
Indicateurs d'assiduité et de résultats (liaisons 12 et 21, SOC-213) ; pastille « suivi en cours » du CPE (SOC-221) ; orientation vers le psychologue ou l'assistante sociale (SOC-216, via les demandes) ; PPRE (35) et MLDS / PSAD (SOC-217, 218) ; écrans d'actions, de réunions et de famille.

## Vérifications
Migration rejouée deux fois en PG16 ; ent-auth, registres, fusion, séparation de routes ; clippy `-D warnings` ; scénario labo `tests_suivi_so7.rs` (joué en CI de cluster).
