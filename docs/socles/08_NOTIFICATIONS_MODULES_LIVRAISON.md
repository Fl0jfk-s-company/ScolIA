# Socle 8 — Notifications : branchement des modules récents (compta, paiements, examens, post-bac, CDI) et « À faire »

Statut : **implémenté ; compilation vérifiée en local ; scénario base (reçu de paiement) ajouté** ; non validé (CI de la PR à venir) ; non prêt pilote, non prêt production.

Audit demandé : « les modules récents envoient leurs notifications web et push mobile par le service existant et apparaissent dans À faire ». Une seule voie : `notifications::notifier_personne` (message dans l'ENT, puis e-mail et push selon les préférences). Nouveau module `ent-db/src/notif_modules.rs` : avis par clé métier (idempotent), porteurs d'un droit calculés (jamais saisis), destinataires de convocation.

## Constat avant le lot, et ce qui est fait
| Module | Avant | Après |
|---|---|---|
| Compta : bon à payer | aucune notification, aucune tâche | `cg_apres_decision` (après chaque décision de la facture) : avis aux porteurs de `factures_fournisseurs.valider` (facture rapprochée), de `budget.voter` (premier bon à payer, seuil de la direction), au déposant (bon à payer donné) ; tâches `compta.bap_comptable` et `compta.bap_direction` (files calculées depuis les droits) |
| Paie : bulletin disponible | **déjà branché** : le dépôt au coffre publie `documents.mis_a_disposition`, `ConsommateurCoffre` prévient l'agent (e-mail, push) par l'avis neutre « Un document vous attend » (Q-D13 : jamais la nature du document) | inchangé (texte volontairement neutre) ; pas de tâche (information) |
| Paiements : reçu, rejet | `notifier_payeurs` n'écrivait **que** dans l'ENT (aucun e-mail, aucun push) ; aucun reçu ; mandats idem | `notifier_payeurs` et l'avis de mandat passent par le service (ENT + e-mail + push) ; **nouveau** reçu (`fin.recu`) pour un règlement manuel et un prélèvement exécuté ; tâche `fin.regler_rejet` pour les payeurs (rejet suivi d'un règlement manuel, facture encore due) |
| Bourses : décision | **déjà branché** (`bourses_b1::notifier_decision`, e-mail et push, sans montant ni motif) | inchangé ; pas de tâche (information) |
| Examens : convocation | aucune notification | `convocations_epreuve` : placement appliqué, place déplacée, épreuve modifiée ; `annulation_epreuve` : épreuve ou session annulée. Élève et responsables (pour un majeur : selon la règle `copie_convocation_majeur`) ; pas de tâche (information) |
| Post-bac : colles | aucune notification | colloscope publié (étudiants et colleurs), colle reportée ou replanifiée (trinôme, colleur remplaçant) ; tâche `postbac.colle_a_noter` (colleur, à défaut file CPGE) |
| CDI : retard de prêt | aucune relance (hors lot BIB2) | `cdi_relances_retard_au` dans les passages quotidiens : l'emprunteur seul (R-CDI4), palier 1 au lendemain de l'échéance, rappel à 7 jours ; tâche `cdi.rendre_pret` (emprunteur avec compte seulement, jamais de liste pour le personnel) |

## Garde-fous
- **Enveloppes externes neutres** : tout kind `fin.*` et `paiements.*` rejoint `canal_externe_neutre` (aucun montant, dette ni rejet sur écran verrouillé ou boîte partagée). Les avis de compta, examens, colles et CDI ne portent ni montant, ni matière, ni titre d'ouvrage, ni nom.
- **Idempotence** : la clé de dédoublonnage et l'événement source de chaque avis sont déduits d'une clé métier ; un rejeu ou un passage quotidien relancé n'envoie rien de plus.
- **À faire** : natures dérivées (`derivee`), donc revérifiées à l'affichage (R-PO3) et rattrapées par le rapprochement toutes les 10 minutes ; l'index ne porte ni fournisseur, ni montant, ni élève nommé (R-PO5). Cinq natures et cinq files (`compta.bap`, `compta.bap_direction`, `fin.facturation`, `cdi.comptoir`, `postbac.cpge`) déclarées, membres calculés.

## Limites connues (à ne pas masquer)
1. **Informations sans tâche** : bulletin, décision de bourse, reçu, convocation sont des informations, pas des actions : elles sont dans les notifications, pas dans « À faire » (qui ne montre que ce qu'il y a à faire).
2. Aucun écran famille de convocations (l'API `/examens/mes-convocations` existe) ni écran emprunteur du CDI : le lien de la tâche CDI mène à « À faire ».
3. Pas de scénario base dédié pour compta, examens, colles et CDI dans ce lot (fixtures lourdes) : requêtes vérifiées contre le schéma migré, compilation et clippy ; scénarios à ajouter avec la contre-revue.
4. SMS non utilisé par ces avis (e-mail et push seulement).
5. Texte des tâches de repli CDI : sans compte, aucune tâche (choix R-CDI4), donc un emprunteur sans compte n'est relancé qu'au comptoir.
