# Socle 25, lots P6b et P6c : plans d'apurement, dossiers de recouvrement, tableau des impayés (livraison)

**Migration :** `5511_paiements_p6bc_plans_dossiers.sql` (plage 5500–5599). **Dépend de :** P6a (situations, PR 530) et donc de P4 et P3. Une seule PR : serveur, web et mobile, empilée sur la 530.

## P6b : plans d'apurement

- **Plan** (`ent_pay_plan`, échéancier `ent_pay_plan_echeance`) : proposé par la comptabilité (`POST /paiements/plans`) sur le dû actuel du foyer, ou demandé par le payeur (`POST /paiements/mes-plans/demande`, retenu ou refusé par la comptabilité). Montant réparti en 2 à 36 mensualités, dernière mensualité ajustée au centime. Un seul plan vivant par foyer.
- **Signature** : par le **seul payeur** du foyer, sur l'empreinte SHA-256 du texte exact qu'il a lu (le serveur refuse une empreinte différente). Le texte vaut reconnaissance de dette [validation juriste à faire sur le texte et sur l'effet sur la prescription]. La signature ouvre une situation `plan` (P6a) : **les relances sont suspendues** tant que le plan vit.
- **Évaluation** (`POST /paiements/plans/evaluation`) : une échéance non couverte après 5 jours de grâce est marquée manquée ; à **deux manquées**, le plan passe en « révocation proposée ». **Rien n'est révoqué seul** : la décision (révoquer ou maintenir) est humaine, motivée, N3. Un plan intégralement réglé est soldé et sa situation close.
- La famille lit des libellés sans vocabulaire de recouvrement (pas de « révocation » ni « manquée »).

## P6c : dossiers et tableau des impayés

- **Dossier** (`ent_pay_dossier`) : mise en demeure, médiation ou injonction de payer. Préparé (pièces, note) par la comptabilité, **décidé par le N3 qui n'est pas son préparateur**, puis **envoyé ou déposé par une personne** (lettre recommandée ou simple ; greffe pour l'injonction), avec la référence d'envoi. Jamais envoyé ni déposé seul. Refusé sous une situation de deuil, avec un plan vivant, sans dette, ou si un dossier de même nature est déjà ouvert.
- **Société de recouvrement** (Q-P8) : non branchée par défaut, aucune route.
- **Purge** (`POST /paiements/dossiers/purge`) : 90 jours après la clôture d'un dossier régularisé (ou clos par plan) et dette à zéro, pièces et note sont effacées ; le dossier garde son squelette. Durée à valider par le DPO.
- **Tableau des impayés** (`GET /paiements/tableau-impayes`) : agrégé par tranche d'ancienneté ; une tranche de moins de 5 foyers est masquée (seuil de diffusion du socle 47).
- Information en trois temps (CNIL) : le palier 1 des relances (P4) reste le premier temps ; le texte du plan et le courrier portent les deux suivants.

## Droits

Lecture : `facturation.lire`. Propositions, préparation, envoi : `facturation.gerer`. Décision de dossier, révocation et maintien d'un plan : `facturation.exporter` (N3). Signature, demande et refus d'un plan : le payeur du foyer.

## Routes (`/paiements/…`)

`GET|POST /plans`, `POST /plans/evaluation`, `POST /plans/{id}/retenue|refus|revocation|maintien`, `GET /mes-plans`, `POST /mes-plans/demande`, `POST /mes-plans/{id}/signature|refus`, `GET|POST /dossiers`, `POST /dossiers/purge`, `POST /dossiers/{id}/decision|envoi|cloture`, `GET /tableau-impayes`.

## Web et mobile

- Web : `/web/plans-apurement` (comptabilité) et bloc « Mon plan de paiement » dans `/web/mes-prelevements` (demander, lire, signer, refuser).
- Mobile (Android et iOS, famille) : section « Mon plan de paiement » en lecture ; signer reste sur le web (D-003).

## Tests

5 tests sur base (`tests_paiements_p6bc`) : plan proposé puis signé par le payeur seul qui suspend les relances ; évaluation sans révocation automatique ; plan demandé par la famille ; dossier avec décision par une autre personne ; purge et tableau masqué sous le seuil. 5 tests purs (`paiements_plans::tests`), 3 tests web, 1 test par plateforme mobile.

## Reste à faire

Signature du plan par passkey (socle 7) ; texte juridique du plan ; envoi par courrier recommandé électronique ; fichier pain.001 des remboursements (P7) ; rapprochement bancaire (P5b).
