# Socle 36, lot SO9 : liaisons (livraison partielle)

Conception : `36_SUIVI_SOCIAL.md` §7.3 (ports exposés), R-SOC11, R-SOC13. Niveau 1 : exige l'attestation du DPO pour la pastille et les agrégats.

## Livré (serveur)
| Port | Contenu |
|---|---|
| `so9_occupation` (agenda, 19) | plages « occupé » d'un professionnel sur une période (93 jours au plus) ; ni élève, ni motif |
| `so9_suivi_existe` (vie scolaire) | « un suivi est en cours » avec une fonction générique (`accompagnement` ou `cellule_de_veille`), jamais la nature psy ou social, jamais pour une information préoccupante ; l'accompagnement n'apparaît que si l'élève a accepté la pastille ; droit `suivi.pastille.lire` (CPE, direction) |
| `so9_statistiques` (pilotage, 47) | agrégats de l'année (entretiens, demandes d'élèves, situations de veille, aides demandées) ; effectif inférieur à 5 masqué ; aucun chiffre d'information préoccupante ; droit `suivi.statistiques.lire` (direction) |
| Routes | `/suivi/liaisons/pastille/{eleve}`, `/suivi/liaisons/statistiques` |

## Hors du lot (se branche côté socles consommateurs)
Application de la remise sur facture (port `aide_decidee`, socle 24, CSOC-16), billet de sortie neutre à l'appel (12, R-SOC7), lecture de l'occupation par l'agenda (19), indicateurs d'assiduité et de résultats pour la cellule (12, 21), alerte de changement de responsable ou d'adresse d'une IP récente (R-SOC40, socle 4), lien d'éligibilité aux bourses (26), plis venant des socles 13, 14, 16, 34 (le port d'entrée `signaler` existe depuis SO3).

## Vérifications
Clippy `-D warnings` ; test unitaire de masquage ; scénario labo `tests_suivi_so9.rs` (joué en CI de cluster).
