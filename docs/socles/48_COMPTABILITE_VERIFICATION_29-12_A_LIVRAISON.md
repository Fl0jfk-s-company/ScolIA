# Socle 48 — vérification du 29/12, lettre A (argent et sécurité)

État : implémenté et essais écrits ; **ni compilé ni exécuté** (compilation faite par la session principale). Migrations 8100 à 8102 (8103 et 8104 libres, aucune table nouvelle).

## Fait

- **CG0** : l'export de facturation ne compte plus en banque un avoir ou un trop-perçu de prélèvement imputé.
- **CG1** : la préparation de clôture liste les factures, règlements et rejets sans écriture et bloque la clôture ; un fait daté d'un exercice clos est passé dans la première période ouverte d'un exercice suivant.
- **CG13a** (deux défauts) : clôture refusée si une balance reprise existe dans l'exercice suivant, et reprise refusée si un exercice antérieur ouvert porte des écritures validées ; les lignes de classe 4 sans tiers lettrées à cheval sur deux exercices sont reportées (plus de non-lettré fantôme).
- **Sécurité** : un personnel ne fait plus de geste financier manuel sur le compte de sa propre famille (règle appliquée à la journalisation, plus contrôles sur réductions, forçage de tarif, exceptions, déduction de crédits, lots de remboursement) ; un crédit saisi à la main doit être validé par une seconde personne avant imputation ou remboursement (garanti aussi en base, 8101) ; l'effacement d'un surendettement est décidé par une autre personne que celle qui a ouvert le dossier.
- **Bourses** : excédent et primes proposés au versement (crédit du foyer, une fois par source, jamais à un organisme) ; les bourses ne profitent plus à un payeur organisme ; une bourse revue à la baisse après émission reprend le trop-déduit ; une prime déjà versée ne s'annule plus.

## Non fait, et pourquoi

- Comptabilisation automatique et contrôles planifiés (continuité CGA-226, tâche de fond) : seul le contrôle bloquant à la clôture est posé.
- Le contrôle d'exhaustivité ne couvre ni les faits CFA, ni les factures à ligne de bourse (compte 441), ni les imputations de crédits saisis à la main : traitement à confirmer par l'expert-comptable.
- Gestes sur sa propre famille non couverts : mandat papier (aucun foyer au journal), réservation de crédit, enveloppes, caisse, création de facture par `service.rs`.
- Aucun réglage par établissement ajouté. Aucune version mobile.
- Les crédits saisis avant la migration 8101 restent imputables sans validation ; les données déjà écrites ne sont pas corrigées.

## Vérification après assemblage (29/12)

Les mentions « non compilé » ci-dessus datent de la rédaction. Ensuite, serveur, API et web (`ssr`) compilés ; essais ciblés de la base et essais de séparation et de contrat de l’API verts sur base locale neuve. Non vérifié : essais unitaires de `ent-api` et du web (mémoire), compilation `hydrate` (wasm), Android, iOS, navigateur.
