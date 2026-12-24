# Socle 25, lots P3a et P3b — créancier, pré-notifications, lots de prélèvements (livraison)

**Migrations :** `5505_paiements_p3a_creancier_prenotification.sql` et `5506_paiements_p3b_lots.sql` (plage 5500–5599 ; 5503 reste réservée à P1d, 5504 est P2). **Dépend de :** P2 (mandats SEPA, PR 500). Une seule PR : P3b ne se comprend pas sans P3a, qui en est la garde.

## Ce qui est livré

### P3a — créancier et pré-notifications
- **Créancier versionné** (`ent_pay_creancier`) : nom, **ICS** (format contrôlé), IBAN et BIC **chiffrés** (+ empreinte HMAC), adresse structurée. Une version ne se modifie ni ne se supprime. Toute version est **proposée par une personne et validée par une autre** (contrainte en base : `valide_par <> propose_par`) ; la comptabilité est alertée. Si le compte change, la version n'est **utilisable que 24 h** après sa validation (R-P2). Une seule version active et une seule proposition en attente par série.
- **Pré-notification** (`ent_pay_prenotification`, lignes en ajout seul) : annuelle (calendrier annoncé) ou **spécifique** (montant ou date modifié depuis la dernière annonce). Délai = `max(jours_prénotification, 2)`. La remise n'est **prouvée** que par l'in-app **et** l'e-mail, ou par un **courrier attesté** (jour et référence). Annulation motivée ; l'annonce précédente redevient alors la dernière.
- **R-P6 en base** : la fonction SQL `ent_pay_echeance_prenotifiee` refuse toute échéance sans annonce prouvée, au bon jour, pour un montant au plus égal à l'annonce, au moins `delai` jours avant. Le déclencheur de `ent_fac_sepa_prelevement` l'exige pour tout prélèvement de lot.
- Paramètres S-173 (seuil de seconde validation du lot, 50 000 € par défaut) et S-174 (premier prélèvement `FRST`, inactif par défaut).

### P3b — lots mensuels
- **Préparation** (`POST /paiements/lots`) : choisit les échéances du mois, **explique chaque foyer écarté** (`ent_pay_lot_ecarte`, 12 codes : mandat absent, suspendu, caduc, autre créancier, pré-notification absente ou inadaptée, déjà présenté, date trop proche, paiement manuel, prélèvement historique ; `plan_apurement` et `dossier_suspendu` sont réservés au lot P6). Contrôle calculé : total du mois précédent, premières présentations, re-présentations, montants hors norme.
- **Validation N3**, puis **seconde validation par une autre personne** au-delà du seuil (déclencheur). Un lot validé est **immuable** ; seules les transitions valides sont possibles ; lignes et écartés ne s'ajoutent que pendant la préparation.
- **Fichier pain.008.001.08 (CORE)** produit par du code maison (`paiements_pain008`) : un `PmtInf` par (date, séquence), `AmdmntInd`/`OrgnlDbtrAcct` pour un avenant (un changement de banque force `FRST`), jours ouvrés TARGET, nettoyage SEPA des libellés. Il est **validé avant d'être consigné** par un validateur structurel (ordre, cardinalités, longueurs, totaux) et, en test, **confronté au schéma officiel** avec `xmllint` (XSD dans `crates/ent-db/fixtures/sepa/`, provenance et empreinte dans `PROVENANCE.md`). Régénération **à l'identique** (instant de création conservé) ; une empreinte différente est un conflit. La production du fichier ne pose jamais « remis ».
- **Remise** : seule l'attestation de dépôt (`POST …/remise`) passe le lot à `remis`, avant l'échéance D-1. EBICS reste refusé (Q-P2).
- **Exécution** : constat « sans relevé » à J+5 ouvrés avec mention au journal financier ; encaissement par le chemin existant ; `derniere_collecte_le` du mandat mis à jour.
- Les prélèvements de lot sont **exclus** de l'ancien export et de l'ancien constat de `finances_sepa` : un lot ne peut pas contourner la validation N3.
- **Événements** `paiements.creancier_*`, `paiements.prenotification_*`, `paiements.lot_*` : identifiants seulement (ni montant, ni IBAN). Journal financier à chaque geste. Tables au registre RGPD (`ent_pay_*`).

### Web
- Dépôt constaté après coup : les lignes annulées entre-temps par une révocation ou une caducité de mandat repartent avec le lot (la banque les prélève), sauf si leur échéance est déjà reprise ailleurs (refus).
- `/web/prelevements` (comptabilité) : créancier (proposer, valider, refuser), pré-notifications (préparer, attester un courrier, annuler), lots (préparer, détail avec foyers écartés expliqués, valider, produire et enregistrer le fichier, attester le dépôt, constater l'exécution, annuler).
- `/web/mes-prelevements` (famille) : les annonces reçues, avec jours et montants. **Aucun IBAN complet affiché.**

### Mobile (P-M1, Android et iOS, famille)
- Module **Prélèvements** (profil famille ; le serveur juge le payeur) : mes mandats avec **IBAN masqué**, **lecture du texte exact puis signature par passkey** (défi `POST …/signature/demarrage`, assertion `POST …/signature`, clé d'idempotence rejouée si l'issue est incertaine, confirmation avant envoi), et les **annonces de prélèvement** (jours et montants).
- Créer un mandat, changer de compte (avenant), révoquer, créancier, lots : web (D-003). Aucune lecture ni écriture en cache hors ligne.
- Fichiers : `core/Prelevements.kt` + `PrelevementsTest.kt`, `app/ecrans/Prelevements.kt` ; `ScolIACore/Prelevements.swift` + `PrelevementsTests.swift`, `ScolIAUI/Prelevements.swift`. Points d'accroche : `Module.PRELEVEMENTS`, `ServiceConnexion.signerDefi`.
- **Vérifié** : cœur Kotlin (`PrelevementsTest` 4/4, suite `:core:test` verte). **Non compilés dans ce conteneur** (comme tout l'existant, `docs/MOBILE.md`) : Compose, cœur Swift et SwiftUI ; la CI mobile les compile.

## Droits
Droits existants : `facturation.gerer` et `facturation.lire` (personnel), `facturation.parametrer` (proposer un créancier), `facturation.exporter` (validation, fichier, remise, annulation, N3). La bascule vers `paiements.*` se fait **une seule fois** au lot P1d.

## Reste à faire (hors P3)
- **Série de facturation** : les factures n'ont pas de colonne « série » ; seule la série `principale` produit des lots.
- **Pré-notification annuelle à l'émission** de la facture : non branchée (elle se prépare à la demande).
- **EBICS** : non activé (Q-P2). **ICS** : format seulement, pas de clé de contrôle.
- **Mobile** : lecture, signature et annonces seulement ; pas de création de mandat ni d'écran comptable (web).
- `plan_apurement` et `dossier_suspendu` : codes réservés, branchés au lot P6.

## Tests
- `paiements_pain008` (6 tests purs) : jours ouvrés et Pâques, nettoyage SEPA, structure, avenant, validateur (ordre, longueurs, totaux).
- `tests_paiements_p3` (3 tests sur base) : second validateur et délai de 24 h, pré-notification prouvée → lot → fichier (schéma officiel) → remise → exécution sans relevé, montant modifié et annonce spécifique, mandat suspendu, immuabilité, seuil de seconde validation, événements sans montant ni IBAN.
- Web : `modules::prelevements::modele` (6 tests).
- Gardes existantes vérifiées : registre des données (45), garde RLS stricte, séparation des routes (72).
