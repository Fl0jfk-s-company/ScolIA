# Socle 49 (paie) — livraison du lot RH6b : tableau des échéances du personnel (persistance)

Migration **2995** (`ent_rh_echeance`, RLS posée dans la migration, +1 au registre des données), dépôt `ent-db/src/paie_rh6.rs`, types `ent-types/src/paie_rh6.rs`, routes `ent-api/src/paie_rh6.rs`. Les dates viennent de la crate pure `ent-rh-echeances` (RH6a, versée) ; ce lot les assemble depuis les contrats signés, les mémorise et les clôt.

**Calcul** (par contrat signé ou en cours) : DPAE, fin d'essai (renouvellement compris), fin de CDD, visite d'information et de prévention (2 mois en alternance), entretien de parcours, bilan à 8 ans ; pour l'établissement : DSN mensuelle du mois précédent et du mois courant (5 ou 15 selon un effectif de 50 salariés ayant un contrat en cours). Une échéance de formalité d'embauche (DPAE, essai, visite) n'est **créée** que si sa date n'a pas plus de 90 jours : l'enrôlement d'un personnel déjà en poste ne crée pas d'alertes anciennes.

**Gestes** (`PgEnt`) :
- `rh_recalculer_echeances_a` (`rh.dossier.gerer`) : établissement entier ou un seul salarié (recalcul incrémental). Idempotent, sérialisé par verrou consultatif. Une date qui change est déplacée sans doublon ; une échéance dont le fait a disparu (contrat rompu, terminé, annulé) est **close** (`contrat_termine` ou `plus_applicable`), jamais supprimée ; une échéance close dont le fait revient est rouverte.
- `rh_tableau_echeances_a` (`rh.echeances.lire`) : échéances ouvertes, dépassées d'abord, filtrées par horizon (0 à 730 jours), niveau `depassee`, `aujourdhui`, `proche`, `lointaine`. Matricule seulement, jamais de nom ni de NIR.
- `rh_echeance_faite_a` (`rh.dossier.gerer`) : preuve obligatoire (note de 3 à 300 caractères, ou document), définitif, **jamais sur sa propre échéance**.

**Routes** : `GET /rh/echeances/tableau?horizon_jours=`, `POST /rh/echeances/recalculer` (corps facultatif `{ "salarie_id" }`), `POST /rh/echeances/{id}/faite`.

**Gardes SQL** : suppression interdite, une échéance « faite » est immuable, le fait générateur (salarié, contrat, nature, clé) ne change jamais.

**Compteurs (règle 28)** : `Action::TOUTES` inchangé (droits existants), gestes du journal RH inchangés, `tests_rls.rs` inchangé (compté depuis le registre), +1 au registre.

## Hors lot (honnête)
- **Tâches et notifications** aux responsables (socle 8) : non branchées. Le tableau se lit et se recalcule à la demande ; la tâche planifiée quotidienne et le recalcul déclenché par chaque événement (contrat signé, avenant, fin annoncée) restent à brancher, en appelant `rh_recalculer_echeances_a` (je n'ai pas modifié `paie_rh2.rs`, que d'autres PR touchent).
- Titres de séjour (RH2c), signalements DSN (RH17c), entretiens réalisés (RH8) : natures prévues par la table, alimentées par ces lots.
- Écrans : tuiles de la direction (RH-W3).
- [NV] Toutes les durées restent celles de RH6a, à faire valider par le juriste (Q-RH5).
