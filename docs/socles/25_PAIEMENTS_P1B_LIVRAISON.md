# Socle 25 — lot P1b « enveloppes de l'accueil » : livraison (2026-12-05)

Réf. : `25_PAIEMENTS.md` §8, §15.5 ; PAY-156, PAY-157 ; CF-62 ; R-P18. Migration **5501**. Statut : **implémenté et testé** (`tests_paiements_p1b`).

- **PAY-156** : l'accueil ou le secrétariat (`facturation.guichet`) enregistre une enveloppe « à remettre » (chèque, espèces, autre ; montant déclaré ; compte du payeur présumé si connu) et obtient un **numéro de reçu d'accueil** continu par établissement. Espèces ≤ 1 000 € (R-P18).
- **PAY-157** : la comptabilité (`facturation.gerer`) **réceptionne** en comptant ; un écart avec le déclaré exige un motif (CF-62) et le signale dans l'événement `paiements.enveloppe_receptionnee` (booléen, sans montant) et le journal financier.
- Annulation motivée d'une enveloppe encore à remettre. Une enveloppe ne change qu'une fois et ne se supprime jamais (garde SQL).
- **Aucun règlement n'est créé** par ce lot : la comptabilité saisit ensuite le règlement imputé (lot P1 suite : lien enveloppe → règlement).
- Écarts assumés : droits `paiements.recevoir` / `paiements.encaisser` du catalogue D-017 à venir ; alerte à la direction par notification (socle 8) à brancher.

## Lot P1c « bordereaux de remise de chèques » (2026-12-05, migration 5502)
PAY-160 : un bordereau numéroté (continu par établissement) regroupe de 1 à 500 règlements **en chèque**, jamais remis, sans doublon ; nombre et total sont **recalculés en base** (contrainte différée de cohérence) ; un chèque n'est remis qu'une fois ; ajout seul. Événement `paiements.remise_cheques` sans montant. Reste : rapprochement au relevé (P5), chèque impayé (P4), annulation d'un règlement non remis (PAY-163).
