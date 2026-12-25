# Socle 25, lot P7b — IBAN de remboursement saisi et lot de virements sortants (livraison)

**Migration :** `5518_paiements_p7b_iban_saisi_lots.sql` (plage 5500–5599). **Dépend de :** P7 (crédits et remboursements, `5510`), P2 (empreinte d'IBAN), socle 48 (moteur de double validation, `controle_validateur`). **Empilé sur** la PR 643 (`claude/paiements-p11-p13`) : la 643 couvre déjà P6a, P6b, P6c et P7 ; ce lot ferme les deux écarts que sa livraison P7 listait (IBAN saisi signé, fichier de virements pain.001).

## Ce qui est livré

### IBAN saisi, signé par passkey
- **Le payeur seul** déclare un compte de remboursement (`POST /paiements/mes-ibans`) : IBAN contrôlé (format **et modulo 97**), **chiffré**, empreinte HMAC, rendu **masqué** seulement. La comptabilité, un non-payeur du foyer, un professeur sont refusés.
- **L'IBAN d'un autre foyer est refusé** : l'empreinte est comparée aux mandats et aux comptes déjà déclarés des autres foyers.
- **Signature par passkey** (`/paiements/mes-ibans/{id}/signature/demarrage` puis `/signature`) : défi tiré par le serveur, lié au texte lu (IBAN masqué, titulaire), à l'intention, au signataire et à un nonce ; à usage unique, 5 minutes, vérification utilisateur exigée ; **preuve en ajout seul** (déclencheur). Mécanisme commun `paiements_signature.rs`, tables `ent_pay_signature_defi` et `ent_pay_signature_preuve`.
- **Demande de virement** (`POST /paiements/mes-credits/{id}/remboursement-iban`) : seulement vers un compte **signé** du même foyer ; la contrainte est aussi **en base** (déclencheur `ent_pay_remboursement_garde`). La validation reste celle de P7 (N3, seconde validation au-delà du seuil).

### Lot de virements sortants (pain.001)
- **Préparation** (`POST /paiements/lots-remboursement`) : des remboursements **déjà validés**, par virement, libres de tout lot ; date d'exécution jour ouvré ; compte émetteur du socle 48. Un remboursement placé dans un lot ne se remet ni ne s'annule seul (`en_lot` dans le DTO) : le lot décide.
- **Double validation, même moteur que le lot de paiement fournisseur** (CG7a) : `PaiementsFournisseursValider` puis `BudgetVoter`, préparateur ≠ premier valideur ≠ second valideur (`controle_validateur`, contrainte en base), réauthentification par mot de passe, seuil `seuil_lot_double_centimes`.
- **Fichier pain.001.001.03** : produit une fois, **scellé**, relu à l'identique (empreinte SHA-256) ; chaque compte (mandat utilisable ou IBAN signé) est revérifié à la génération.
- **Remise à la banque** : chaque remboursement passe à « remis » (l'exécution se constate ensuite par le geste de P7). **Annulation** d'un lot non remis : les remboursements restent validés et redeviennent libres.
- Événements `paiements.iban_remboursement_*` et `paiements.lot_remboursement` : identifiants seulement. Journal financier à chaque geste. Restauration d'une sauvegarde : lots « validé », « généré » ou « remis » signalés à vérifier sur le portail bancaire (jamais remis une seconde fois).

### Web
`/web/mes-ibans` (famille : déclarer, signer par passkey, demander le virement) et `/web/lots-remboursement` (comptabilité : préparer, soumettre, valider, fichier, remettre, annuler), liens depuis « Mes crédits » et la page « Recouvrement ». Aucun IBAN complet affiché.

## Droits
`facturation.gerer` pour préparer, soumettre et annuler ; `paiements_fournisseurs.valider` puis `budget.voter` pour valider ; `paiements_fournisseurs.valider` pour le fichier et la remise ; lecture `facturation.lire`.

## Reste à faire
- **Mobile** : non traité ici (le choix d'un IBAN saisi et la signature restent sur le web, tâches complexes, D-003).
- **Écriture comptable de la remise** (lot P11) et **rapprochement bancaire** de l'exécution (lot P5b) : la remise du lot ne génère pas d'écriture.
- Version du pain.001 et contrôle XSD du fichier sortant : à valider (NV) avec la banque.
- Aucune notification au payeur à la remise du lot (le payeur voit l'état dans « Mes crédits »).

## Tests
`tests_paiements_p7b` (2 tests sur base) : IBAN déclaré par le payeur seul, scellé, jamais celui d'un autre foyer, signature et rejeu, preuve en ajout seul, virement refusé tant que non signé, validation N3 ; lot : droits, lot vide, doublon, remboursement non validé, garde de la base. Tests unitaires : texte signé sans IBAN complet, haché dépendant de l'empreinte. Web : `modules::virements::modele`. **Non couvert par un test sur base** : le parcours complet du lot en double validation (préparation, deux valideurs, fichier, remise), qui exige le jeu de rôles du socle 48 ; sa règle est la `controle_validateur` partagée et déjà testée par CG7a.

## Reprises de contre-revue (2026-12-22)

Faits, vérifiés en SQL sur PG16 (les tests labo d'`ent-db` ne se compilent toujours pas dans l'environnement de travail, faute de mémoire) :

- **Double versement (PA-07)** : un lot dont le fichier est produit ne s'annule que sur motif et déclaration explicite « fichier non déposé » (`annule_fichier_non_depose`, `annule_par_user_id`, contrainte `ent_pay_lot_remboursement_annul_chk`, exemption de la neutralisation à la restauration), et seulement par qui détient `PaiementsFournisseursValider` dès l'état `valide`.
- **Remboursement annulé au lot (chèque impayé)** : `exiger_hors_lot` est dans `annuler_remboursement_tx` (donc aussi pour `reprendre_credits_tx` de la PR 643 : le constat d'impayé demande d'abord de traiter le lot) ; le déclencheur de `ent_pay_remboursement` refuse le passage à `annule` tant que `lot_id` est posé ; le fichier est refusé si une ligne n'est plus `valide` ou si le nombre diffère de `nb_paiements`, ou si la date d'exécution est passée.
- **Compte figé** : `iban_fige_empreinte` est posée à la préparation du lot, recomparée à la validation et à la production du fichier ; un avenant au mandat entre-temps oblige à refaire le lot.
- **Web** : motif obligatoire, lien d'enregistrement du fichier pain.001, texte et intention affichés avant la signature par passkey, foyer choisi dans une liste.

Reste ouvert (mineur M2) : à la restauration, la table de lots reste en `Verification` (pas d'annulation d'office, car les remboursements resteraient rattachés à un lot annulé).

## Passe de sécurité (2026-12-25, migration `6978_paiements_iban_saisi_gardes.sql`)

- **R-P28 vaut pour un IBAN saisi** : signé depuis moins de 30 jours (l'âge part de la **signature**, pas de la déclaration), il demande deux personnes, 48 heures et un avis au payeur. Le délai vaut aussi pour les **lots** (préparation, fichier) et il est garanti en base ; l'écran des lots montre les virements retenus et leur date.
- **Cumul** : le seuil additionne aussi les remboursements vers le même IBAN saisi.
- **Retrait d'un compte** (`POST /paiements/mes-ibans/{id}/retrait`, bouton « Retirer ce compte ») : par le seul payeur qui l'a déclaré, définitif ; un virement demandé ou validé vers ce compte ne part plus, sauf fichier bancaire déjà produit.
- **Compte d'un autre foyer** : seul un IBAN **signé** et non retiré bloque un autre foyer (un IBAN seulement déclaré privait le vrai titulaire du sien) ; contrôle refait à la signature, sous le même verrou.
- Chaque payeur ne voit que **ses** comptes déclarés, pas ceux d'un autre payeur du foyer.
