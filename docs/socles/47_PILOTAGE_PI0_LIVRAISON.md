# Socle 47 (pilotage), lot PI0 — correctifs du copilote : livraison

**Date :** 2026-12-08. **Branche :** `claude/project-thread-ogx09k-pi0` (issue d'ENT). **Migration :** **2940** `ent_pil_consultation` (fin de `MIGRATIONS`, règle 38 ; compte RLS de `tests_rls.rs` : +1). `Action::TOUTES` inchangé. Serveur seulement, pas prêt pilote.
**Conception :** `47_PILOTAGE.md` §3.2 et §3.3 (conception tenue sur la branche de conception, absente d'ENT).

## Corrigé
* **RD-01** : le copilote prend le **jour de l'établissement** (`aujourdhui_etablissement`), plus `today_utc()` : entre minuit et 2 h (Paris) l'effectif « au » et la fenêtre d'absences ne sont plus ceux de la veille.
* **RD-02** : l'intention « absences non justifiées » (code inchangé pour l'API) répond « absences à traiter, comptées par séance » et précise que ce ne sont pas des demi-journées non justifiées au sens légal ; le renvoi vers l'indicateur `assiduite.demi_journees_non_justifiees` viendra avec PI1.
* **RD-03, RD-04** : droits par **actions du catalogue** et délégations (D-017) : effectif `eleves.lire` (établissement), absences `absences.lire` (toute portée, le filtre par élèves suivis restant en place), impayés `facturation.lire`, élèves sans compte `eleves.gerer`. Le repli silencieux d'un rôle inconnu sur « parent » disparaît : un rôle inconnu est refusé.
* **RD-05** : journal `ent_pil_consultation` en ajout seul (UPDATE, DELETE, TRUNCATE interdits) : qui, quand, intention, refusée ou non, nombre d'élèves **nommés** ; ni le texte de la question ni les noms. Écrit pour toute question, refus compris.

## Reste à faire (PI0 non terminé)
* **RD-06** : classe désignée par un code texte sans année ni distinction classe/groupe (ambiguïté « 4B : classe ou groupe ? »).
* **RD-07** : impayés par agrégat SQL daté (aujourd'hui toutes les factures sont chargées en mémoire, sans date « au »).
* **RD-08** : déclaration du copilote au registre `ent-ia` et ses trois tests de garde (registre non prêt : fiche du contrat à écrire).
* Test dédié « autour de minuit, heure de Paris » : le scénario vérifie seulement que le jour rendu est celui de l'établissement.
* Les rôles de délégation dont le droit `eleves.lire` n'a qu'une portée de classe ne reçoivent plus l'effectif total (comportement voulu, à confirmer).
