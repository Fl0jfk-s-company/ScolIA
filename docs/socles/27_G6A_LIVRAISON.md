# Socle 27 — palier G6a : gels, échéances, conservation intermédiaire (livraison)

État : **implémenté, testé en partie en local** (voir « Limites »), non validé par Florian, non prêt pilote. Aucune destruction : rien dans ce palier n'efface une donnée.

## Fait
| RGP | Contenu | Où |
|---|---|---|
| 272, 273 | Poser et lever un gel (`conservation.geler`, motif de levée exigé) ; gels de demande de droit et de créance non levables à la main | `conservation_moteur.rs` |
| 274 | Prolonger la revue ; rappel journalisé une fois par échéance de revue | idem |
| 146 / R-RG19 | `conservation_geler_pour_demandes_ouvertes` : un gel par demande ouverte, levé à la clôture par `conservation_lever_gels_de_reference` sans toucher aux autres gels | idem |
| 260 | Échéance d'un objet à partir de son fait générateur, **règle validée seulement** (R-RG1), version de règle conservée, idempotent (R-RG39) ; recalcul explicite | idem |
| 177 | Passage en conservation intermédiaire à échéance, réversible, journalisé dans `cons_execution` ; un gel ne l'empêche pas (il ne bloque que le sort final) | idem |
| 178 | Retour à l'utilité courante (`conservation.intermediaire.rendre`, motif) | idem |
| 275 | Lecture des objets en intermédiaire, tracée avant d'être servie (R-RG8) | idem |
| 232–234, 288 | Tableau de bord : volumes, sorts finaux à douze mois, gels ouverts et à revoir, catégories non validées (compteurs seulement, R-RG32) | idem |
| garde | `objet_gele`, `objet_en_intermediaire` : gardes pour les lots (G7) et les socles propriétaires | idem |

Droits ajoutés : `conservation.geler`, `conservation.intermediaire.lire`, `conservation.intermediaire.rendre` (direction par défaut ; personne d'autre).

## Limites et suite
- **Tranche G6b-1 (même branche)** : `conservation_synchroniser_gels_demandes` réconcilie, par tâche de fond et sans toucher au guichet G3a, les gels avec les demandes de droit (ouverte : gel du sujet ; close ou refusée : levée de ce seul gel ; rouverte : regel). `conservation_enregistrer_faits` enregistre en lot les faits générateurs d'une fin d'année ou d'une sortie (RGP-176), en comptant les catégories sans règle validée. Tests `g6b_*`. Il reste à planifier la tâche et à brancher les socles propriétaires.
- **Tranche G6b-2 (migration 2549, `conservation_sortie.rs`)** : sortie d'élève par **ports** (trait `PortsSortie`, tests avec doubles) : prévenir la famille (socle 8), couper les diffusions (8, 16, 17), désactiver le compte à la date de fermeture (2), réactiver à la réintégration (RGP-171 à 174, CL27-05). Étapes datées, passe idempotente et reprenable après la panne d'un seul producteur ; la réintégration ne change rien si le port échoue. Un objet rendu à l'utilité courante repart à zéro sur un nouveau fait (correctif du moteur de G6a). **À brancher par chaque producteur** : une implémentation de `PortsSortie`, l'appel de `conservation_declarer_sortie` sur l'événement `eleve.sortie`, la planification de la passe. RGP-170 (effacement des sanctions) reste à faire avec l'exécuteur du socle 13.
- **Tranche G6c (migration 2555, `conservation_effacement.rs`)** : effacements accordés (RGP-158) par port `ExecuteurEffacement` : planification refusée sans décision « accordé » ou « partiel » ; tout autre gel que celui de la demande bloque l'objet (raison `gele`, l'exécuteur n'est pas appelé) ; cinq tentatives ; ligne exécutée = preuve immuable (trigger) ; rejeu après restauration (R-RG22, RGP-283) qui échoue bruyamment. Numéro 2555 : 2550 à 2554 restent réservés à G7, G8, G9, G10 et G12. Le guichet G3a ne planifie pas encore : il faut qu'il (ou le socle propriétaire) appelle `conservation_planifier_effacements` après `droits_decider`.
- **Non branché** : aucun socle ne déclare encore de fait générateur (`conservation_enregistrer_fait`), et la création d'une demande de droit (G3a) n'appelle pas encore `conservation_geler_pour_demandes_ouvertes` ; la clôture n'appelle pas la levée. À brancher avec G6b.
- **Reste du G6** : fin d'année (`annee.cloturee`), sortie d'élève (effacement des sanctions RGP-170), effacements accordés (RGP-158), exécuteur des sanctions (avec 13 D7) : lot G6b, migration 2549.
- **Validation** : tests sur base de `tests_rgpd_g6a.rs` (4) et garde-fous registre, catégories, RLS, extrait, migrations (règle 38) exécutés en local sur PostgreSQL 16 (compilation allégée : on retire temporairement les autres `mod tests_*`). Suite complète d'ent-db non exécutée : la CI la passera.

## G6d : branchement du socle 13 (migration 2557)
`ent_dis_eleve_gele` (garde unique de la tâche d'effacement des sanctions et des purges de la discipline) répond aussi « gelé » quand le moteur de conservation porte un gel ouvert sur l'élève (demande de droit ouverte, signalement, contentieux : R-RG19). Dans l'autre sens, `objet_gele(« eleve », id)` voit les gels de la discipline (`ent_dis_gel` : recours, contentieux, réquisition), pour que les lots G7 excluent « procédure disciplinaire en cours » (§8.3.4). Numéro 2557 (2556 reste réservé à `rgp_demande_sujet`). Test : `g6d_gardes_gel_discipline_et_conservation_se_voient`, plus les 11 tests de D7 rejoués.

## Correctifs de revue
- Un gel disciplinaire ouvert (`ent_dis_gel`) bloque aussi l'effacement accordé (G6c).
