# Socle 49 — lot RH1a « employeur, salariés, NIR et IBAN » : livraison

**Statut** : implémenté ; tests `tests_paie_rh1` (6) et `tests_paie_rh0` (3) joués sur une base locale ; règles pures testées (`domain-eleve::paie_rh`). Migration **2981**. Suite : RH1b (dossier, pièces attendues, espace salarié en lecture), puis RH2 (contrats).

## Ce qui est livré
* **Employeur (RHP-100)** : raison sociale, SIRET (14 chiffres, unique par établissement), convention EPNL seule (`idcc` = 3218 ou vide, D-048), logiciel de paie. Droit `rh.parametrer`.
* **Salarié** : un agent du socle 6 devient salarié d'un employeur (une seule fois par employeur, matricule unique par employeur). **NIR contrôlé** (15 caractères, clé, Corse 2A/2B) puis **scellé** (AES-256-GCM, `champs_chiffres`, AAD = table, colonne et ligne : un chiffré copié sur une autre ligne ne s'ouvre pas). Listes et fiches : **masques seulement** (`2 69 •• •• ••• ••• 80`). Droits `rh.dossier.gerer` (écrire) et `rh.dossier.lire` (lire, masques).
* **Lecture en clair** (`rh_lire_nir_a` : `rh.dossier.gerer` ; `rh_lire_iban_a` : `paie.payer` ou `paie.iban.valider`) : **journalisée** dans `ent_rh_journal` (RHP-247), table en ajout seul qui ne garde que des codes et des identifiants.
* **IBAN à deux personnes (R-CG47, §22.1)** : demande par la gestion RH (clé mod 97 et longueur contrôlées), décision par `paie.iban.valider` d'une **autre** personne (service et contrainte de base) ; l'IBAN du salarié ne change qu'à l'acceptation ; une nouvelle demande remplace celle qui attend (une seule en attente par salarié) ; un refus porte un motif codé.
* Cloisonnement : clés composites (établissement, id) et RLS ; registre des tables (domaine `paie_rh`, aucun export de portabilité avant la double validation D-041), champs scellés déclarés, garde RH0 inchangée (les colonnes `iban`/`nir` ne vivent que dans `ent_rh_*`).

## Écarts assumés avec §25
* La RLS est posée dans 2981 et non en 2994 (aucune table de paie ne reste un instant sans RLS) ; 2994 gardera le registre E12 et les tables suivantes.
* Pas de `nir_cle_id` ni `iban_cle_id` : la clé de travail est dérivée de `ENT_SECRETS_KEY` (`champs_chiffres`) ; l'AAD tient lieu d'identifiant d'usage. `ent_rh_ccn_categorie` est reporté à RH11 (référentiel CCN). `ent_rh_journal` est ajouté (RHP-247).
* Pas encore de routes HTTP ni d'écrans : le dépôt `PgEnt::rh_*_a` est l'autorité, les routes viennent avec RH1b.

## Pièges de §22.2 couverts ici
NIR par l'API (jamais renvoyé, ni dans les DTO ni dans Debug) ; salarié d'un autre établissement (cloisonnement, testé) ; accès sans droit (aucun profil historique n'a de droit RH ou paie).
