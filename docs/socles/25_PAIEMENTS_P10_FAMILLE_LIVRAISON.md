# Socle 25, P10 / P-W6 / P-M1 — reçus et attestation de paiement des familles (livraison)

**Date :** 2026-12-19. **Niveau : implémenté + testé en local ; non validé par Florian ; pas prêt pilote.** Pas de migration (lecture seule, calcul à la demande).

## Constat de départ (sur `ENT`)
Déjà là : `/web/mes-factures` (comptes, échéancier, mandats masqués), `/web/mes-mandats` (P2), mobile « Mes factures » (lecture seule). **Manquait** côté famille : les reçus des paiements et l'attestation de paiement (fiche P10, écran P-W6), absents du web et du mobile. P1d (reçus et quittances **stockés**), P3 à P7 et P8 ne sont pas sur `ENT` : les écrans qui en dépendent (plan d'apurement demandé en ligne, quittance stockée, paiement par carte) ne sont **pas** codés ici.

## Livré
- **Serveur** : `GET /finances/famille/paiements?foyer_id=&du=&au=` (`ent-db/finances_famille_paiements.rs`, `ent-api/finances_famille_paiements.rs`). Réservé au **payeur du foyer** (lien actif payeur, ou élève majeur payeur) ; tout autre appelant reçoit 403, jamais une liste vide. Encaissements des pièces non brouillon du foyer, **dates de Paris** (règle 33), période bornée à 550 jours (400 au-delà ou si la fin précède le début). Montants en centimes ; **jamais d'IBAN, de payeur tiers ni de détail d'un autre foyer**. Rien n'est stocké.
- **Web** : `/web/mes-factures/paiements/:foyer` (lien « Mes reçus et attestation de paiement » sur chaque compte). Choix de l'année scolaire (celles des pièces émises), tableau des paiements, total ; impression par le navigateur (les commandes sont masquées à l'impression, `.sans-impression`). Aucune donnée autre que des montants.
- **Mobile** (Android et iOS, un seul écran « Mes factures ») : reçus de la dernière année scolaire sous chaque compte, total payé ; lecture seule, pas de cache hors ligne.

## Tests
- `tests_finances::finances_http_droits_isolation_famille` : payeur 200 (total = somme des lignes), période de plus de 18 mois 400, non-payeur (comptabilité) 403.
- Web : `modules::finances::modele` (années proposées, période du 1er septembre au 31 août, libellés de moyens).
- Mobile : `FacturesFamilleTest` (Kotlin) et `FacturesFamilleTests` (Swift), **non exécutés ici** (pas de chaîne Android/iOS dans l'environnement).

## Reste à faire (hors ce lot)
- Quittances et reçus **stockés** (immuables, régénération à empreinte identique) : P1d.
- Attestation par élève et par catégorie, attestation de frais de garde des moins de 6 ans (CGI 200 quater B) : demandent la catégorie d'article sur les lignes et la ventilation du paiement par élève.
- Demande en ligne d'un plan d'apurement (P6b), signature du mandat par passkey sur mobile (P-M1), paiement par carte (P8, bloqué par Q-P1, derrière le trait `PaiementEnLigne`).
