# Socle 25 — lot P1a « caisses » : livraison (2026-12-04)

Réf. : `25_PAIEMENTS.md` §8, §15.5, §21, §23 (lot P1) ; PAY-158, PAY-159, PAY-161, PAY-166 ; CF-61, CF-62 ; R-P18. Migration **5500**.
Statut : **implémenté et testé** (tests `tests_paiements_p1a`), pas encore validé par un utilisateur.

## Ce que le lot livre
- **Plafond des espèces (R-P18, D. 112-3)** : un règlement en espèces est refusé au-delà de 1 000 € pour un foyer et un jour (le cumul
  compte : fractionnement artificiel interdit), sous le verrou du foyer (`finances_sepa.rs`). Les autres moyens n'ont pas de plafond.
- **Caisses** (`ent_fin_caisse`) : une par lieu, permanente ou temporaire (voyage), libellé actif unique, archivage (jamais de suppression).
- **Sessions** (`ent_fin_caisse_session`) : une seule ouverte par caisse ; le fond d'ouverture est le comptage de la clôture précédente.
- **Mouvements** (`ent_fin_caisse_mouvement`, ajout seul) : encaissement d'un règlement en espèces (une fois, même montant), apport,
  retrait (motif), remise en banque (numéro de bordereau). La caisse ne sort jamais plus qu'elle ne contient. Correction par
  **contre-passation** motivée (une fois, jamais d'une contre-passation, jamais si le solde devenait négatif).
- **Clôture** : comptage par coupures (`ent_fin_caisse_comptage`, aucun JSON), écart motivé obligatoire, **second comptage identique
  au-delà de 500 €** (S-170). Le théorique, le compté et l'écart sont figés.
- **Journal d'une caisse** (PAY-166), journal financier (`ent_fin_journal`) à chaque geste, événements `paiements.caisse_ouverte`,
  `paiements.caisse_close`, `paiements.mouvement_caisse` **sans montant** (liste blanche dans `CLES_PAR_TYPE`).
- Routes `/paiements/caisses…`, `/paiements/sessions/…`, `/paiements/mouvements/…`.

## Écarts assumés (à reprendre dans les lots suivants)
- **Droits** : `facturation.gerer` (écriture) et `facturation.lire` (lecture). Les droits `paiements.*` du catalogue D-017 (§17.1)
  viennent avec le lot de droits ; aucune action n'est inventée ici.
- **Second comptage** : exigé et rapproché du premier, mais pas encore confié à une **seconde personne** authentifiée (séparation des
  tâches R-P22) : lot P1 suite, avec la ré-authentification N3.
- Restent pour P1 : enveloppes de l'accueil (PAY-156/157), bordereaux de remise de chèques (PAY-160), chèque impayé (PAY-162),
  annulation d'un règlement (PAY-163), saisie en série (PAY-155), reçus stockés (PAY-165), paiement par un tiers (PAY-219).
