# Socle 8, lot N12 — personnels (livraison)

Statut : **implémenté, testé par scénarios Postgres (exécutés par la CI)**, pas validé en pilote. Migration **3811**.

## Ce que le lot livre (`ent-db`, `ntf/personnels.rs`)

| Fonction | Rôle |
|---|---|
| `indisponible_jusqua` | 3ᵉ étage des heures calmes (§9.3) : fin de la pause choisie par l'agent (jusqu'à la fin du jour indiqué, heure de l'établissement), de son absence en cours (plages non retirées sinon intervalle ; états effectifs seulement : un signalement n'a aucun effet, R-AP46) ou de sa suspension d'engagement datée. Branchée dans `aviser` (`ContexteTemps.indispo_jusqua`) : un personnel en congé ne reçoit ni U0 ni U1 sur un canal externe pendant son absence (reportés à son retour) ; U2 et U3 partent comme avant. L'ENT reste immédiat. |
| `ouvrir_suivi`, `renouveler_suivi`, `terminer_suivi` | NTF-153 : un personnel suit un élève, 93 jours au plus (borne en base), un suivi en cours par personnel et élève, natures du catalogue (aucune = toutes), renouvellement qui clôt le précédent. |
| `suivis_de_l_eleve`, `mes_suivis` | Les personnes qui suivent un élève pour une nature à un instant ; mes suivis, jamais ceux des autres. |
| `charge_par_groupe` | NTF-155 : avis reçus par semaine et hors horaires, par nature d'engagement, **groupes de moins de trois personnes omis**. |

Tests : `tests_notifications_n12.rs` (3 scénarios) et 3 tests purs. Registre des données : 2 tables.

## Limites connues (à ne pas masquer)

1. **Pas de route ni d'écran** : service Rust appelable ; écrans au lot N14.
2. **Le suivi n'ajoute pas encore de destinataire** à un avis : `suivis_de_l_eleve` fournit les personnes, l'expédition des natures de la vie scolaire les ajoutera avec N11 (bascule des émetteurs), qui relit le droit de lecture de chaque nature à la remise. Le droit d'ouvrir un suivi (`notifications.suivi_eleve`) est contrôlé par l'appelant.
3. **Suspension d'engagement sans date de fin** : non lue comme indisponibilité (elle reporterait les avis sans terme).
4. **Charge** : « hors horaires » fixé à avant 7 h 30, à partir de 18 h 30 et week-end (pas de réglage) ; indicateur par fonction administrative non disponible (nature d'engagement utilisée à défaut).
5. La famille n'est pas informée d'un suivi (Q-N43, à confirmer par la direction).
