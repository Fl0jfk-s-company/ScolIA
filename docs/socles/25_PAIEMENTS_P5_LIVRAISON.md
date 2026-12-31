# Socle 25 — Paiements, lot P5 (relevés bancaires et rapprochement) : livraison

Statut : implémenté et testé en local ; non validé en pilote.

## Contenu
- **Lecteurs de relevés** (`ent-bank::releve`) : camt.053/054 (XML lu sans DTD ni entités, profondeur et nœuds bornés, document tronqué refusé, soldes vérifiés : ouverture + mouvements = clôture, sinon refus) et CSV paramétrable (profil : séparateur, colonnes, format de date ; ligne tronquée = fichier refusé). Montants signés en centimes, EUR seul.
- **Migration 5508** : `ent_fin_releve_profil`, `ent_fin_releve` (ajout seul, idempotent par empreinte du contenu canonique), `ent_fin_releve_ligne` (ajout seul), `ent_fin_rapprochement` (annulation motivée seulement). RLS par `ent_rls_poser`, tables au registre des données.
- **Serveur** (`/paiements/banque/...`) : profils, import (13 Mo max, fichier source conservé comme objet privé), lignes, rapprochement automatique, exceptions avec suggestions, affectation manuelle, annulation motivée, état.
- **Rapprochement automatique « certain seulement »** : identifiant de bout en bout de prélèvement (exécuté ou rejeté), virement citant exactement une facture ouverte au montant exact du reste (règlement désigné créé), règlement existant retrouvé par référence ou par montant + date unique, frais bancaires (écriture au 48, jamais sur une famille). Tout le reste va aux exceptions.
- **Web** : page `/web/rapprochement` (import, rapprochement, relevés, exceptions) ; lien depuis la page Comptabilité.

## Sécurité et données
- Droits `facturation.gerer` / `facturation.lire` (bascule vers `paiements.*` prévue en P1d).
- IBAN jamais stocké en clair : empreinte HMAC + forme masquée.
- Événements `paiements.*` sans montant ni IBAN ; journal d'audit pour chaque acte.

## Limites connues
- Pas d'écran mobile (lot comptable, hors appli quotidienne).
- Bordereaux de remise chèques/espèces : rapprochement par règlement individuel (montant + date) en attendant la PR 270 (P1c).
- Défaire le rapprochement d'un prélèvement reste à P4 (retours R-transactions) ; refusé aussi pour les règlements créés par le rapprochement et les frais déjà comptabilisés.
- Aucune entrée de menu dédiée.

## Vérifications locales
`ent-bank` (17 tests), `tests_paiements_p5` (6 tests DB), `ent-web-app` (rapprochement, check natif et wasm), clippy `-D warnings` sur ent-db/ent-api/ent-bank/ent-types, fmt.

## Complément du 2026-12-30 (migrations 8585 et 8586)
- Un crédit unique égal au total d'un bordereau de chèques est rapproché seul (une seule ligne et aucun règlement isolé
  de ce montant ; sinon file d'exceptions, avec le bordereau proposé).
- P9 : la famille est avisée quand le solde de cantine franchit le seuil bas puis le plancher ; une recharge en espèces
  s'encaisse en caisse (choix dans « Enregistrer un mouvement »).
- Reste : versements du prestataire de paiement (non choisi) ; P13 recours contre un co-signataire et décès d'un
  co-signataire, qui attendent l'enregistrement des signataires et de la clause de solidarité (FAC-215, lot F4).
