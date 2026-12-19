# Socle 25, lots P6a, P6b et P7 — relances, plans d'apurement, remboursements (livraison)

**Migrations :** `5509_paiements_p6_recouvrement.sql` (P6a et P6b) et `5510_paiements_p7_remboursements.sql` (P7), plage 5500–5599 ; 5503 reste réservée à P1d. **Dépend de :** F0, F2, P2 (signature par passkey, IBAN du mandat), socle 48 (moteur de double validation des lots).
**Statut :** implémenté et testé en local (serveur, web). **Mobile : non livré** (voir « Reste à faire »).

## Ce qui est livré

### P6a — relances graduées
- **Jamais envoyée seule** : le balayage (`POST /paiements/recouvrement/balayage`, date injectée côté bibliothèque) **propose** une relance par dossier et par palier ; un humain l'envoie ou l'annule (motif obligatoire pour annuler).
- **Cinq paliers** : 0 information (J-3), 1 rappel courtois (J+7), 2 relance avec proposition de plan (J+30), 3 mise en demeure (J+60), 4 médiation ou recouvrement (J+90). **Paliers 3 et 4 : décision de la direction** (`FacturationPilotage`), vérifiée par le service **et** par une contrainte de la base.
- **Aucun frais de relance** (CPCE L. 111-8) : aucune colonne de frais n'existe, ni dans les tables ni dans les DTO.
- **Jour d'envoi** : jamais un vendredi ni la veille d'un jour férié pour les paliers 2 et 3 (jours fériés français calculés, Pâques par la méthode de Meeus).
- **Situations choisies par la comptabilité, jamais déduites** : oubli, contestation, plan, difficulté, deuil, conflit parental, procédure, autre. Un **deuil** annule les propositions en cours ; une situation qui suspend, ou un **plan signé**, suspend toute relance. Historique en ajout seul, seule la fin se pose.
- **Prescription** (R-P14) : alerte à 18 mois, prescription à 24 mois après la plus ancienne échéance impayée.
- **Destinataire** : le payeur seul reçoit la relance ; un non-payeur, un élève ou un professeur n'a rien. Événements `paiements.relance_*` : identifiants seulement (ni montant ni nom ni `eleve_id`).

### P6b — plans d'apurement signés
- Le payeur **demande** un plan (montant mensuel, jour 1 à 28) ou la comptabilité le **propose** (échéancier fixé, jamais plus que le dû exigible) ; le payeur le **signe par passkey** (texte présenté et empreinte, usage unique, preuve en ajout seul et recalculable : `GET /paiements/plans/{id}/preuve`).
- Un plan actif suspend les relances. Le suivi (`POST /paiements/plans/suivi`) marque les échéances payées ou manquées ; **deux échéances manquées → proposition de révocation seulement** : la révocation, le maintien ou l'annulation sont décidés par une personne.

### P7 — remboursements
- **Sources** : règlement non imputé (trop-perçu), avoir libre, ou crédit manuel (excédent de bourse ou de voyage, caution, départ) avec **justification obligatoire**.
- **Le payeur choisit** : virement (IBAN du mandat ou IBAN saisi, contrôlé modulo 97 et **signé par passkey**), chèque, ou imputation sur une facture **du même foyer** (jamais sur un autre foyer ; pas d'imputation d'un crédit manuel). L'IBAN d'un autre foyer est refusé. Aucun remboursement (virement ou chèque) tant que le foyer a une dette exigible : on impute.
- **Lot de virements** : préparation, soumission, **double validation** (même moteur que les paiements fournisseurs, `controle_validateur`, ré-authentification par mot de passe), fichier pain.001 identique à chaque lecture, remise à la banque. Le compte du foyer déduit un crédit dès qu'il est accepté.
- Crédit sans réponse depuis 90 jours ou crédit d'un départ : « dormant », signalé, jamais perdu.

### Web
`/web/mes-relances` et `/web/mes-remboursements` (famille : demande et signature d'un plan, choix du mode de remboursement) ; `/web/recouvrement` et `/web/remboursements` (comptabilité : propositions, décision, situations, plans, lots). Liens depuis la page « Factures ». Aucun IBAN complet affiché.

## Droits
`FacturationGerer` / `FacturationLire` pour le personnel ; paliers 3 et 4 : `FacturationPilotage` (Administrateur, Direction) ; validation d'un lot : `PaiementsFournisseursValider` puis `BudgetVoter`, deux personnes différentes du préparateur.

## Reste à faire
- **Mobile (Android et iOS) : non livré.** Écran famille en lecture seule à concevoir et à tester sur les deux plateformes (contrat `contrat/mobile`, fixtures) ; la signature du plan et le choix d'un IBAN restent sur le web (tâches complexes, D-003).
- **Écriture comptable de la remise du lot** (lot P11) et **rapprochement bancaire** du versement (lot P5b) : le lot passe à « remis » sans écriture automatique.
- **Qualification juridique** de la signature d'un plan comme reconnaissance de dette, **version du pain.001** et textes des relances : à valider par un juriste (NV).
- La « plage calme » (pas de relance le jour d'une échéance de prélèvement) n'est pas appliquée à la proposition.
- Restauration d'une sauvegarde : les lots validés ou générés sont neutralisés (annulés), comme pour les lots fournisseurs.

## Tests
`tests_paiements_p6` et `tests_paiements_p7` (sur base) ; tests unitaires purs : paliers, jours fériés et envoi, prescription, échéancier, états d'échéances, texte de signature. Web : `modules::recouvrement::modele`, `modules::remboursements::modele`.
