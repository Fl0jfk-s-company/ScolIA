# Socle 42 « Sorties et voyages » — lot V11a « bilan et clôture » : livraison

Branche `claude/voyages-v11a` (empilée sur V5a). Conception : `docs/socles/42_SORTIES_VOYAGES.md` §12.6, §15.5, VOY-227, VOY-230, VOY-231, VOY-239.

**Statut : implémenté ; compilation vérifiée en local, tests de base exécutés par la CI uniquement** ; non validé par Florian, non prêt pilote.

## 1. Livré

- **Bilan pédagogique** (`POST /voyages/{id}/bilan/pedagogique`, porteur ou `voyages.valider`) : texte (obligatoire), bilan des incidents (sans santé ni discipline nominative), brouillon puis « terminé ». Sortie `rentree` seulement.
- **Coût réel** (`POST /voyages/{id}/bilan/cout-reel`, comptabilité `voyages.argent`) : saisi en euros (en attendant les factures fournisseurs du socle 48) ; se corrige tant que le solde n'a pas été décidé. **Recettes** = argent versé par les familles + aides du suivi de l'argent (V2) ; **solde** = recettes − coût réel.
- **Décision du solde** (`POST /voyages/{id}/bilan/decision`) : excédent **remboursé** ou **affecté** (motif obligatoire) par la comptabilité ; **déficit pris en charge par l'établissement** par la direction. Cohérente avec le signe du solde, une seule par sortie, en **ajout seul**. Aucun rappel aux familles (R-SV3). Solde nul : aucune décision requise.
- **Clôture** (`POST /voyages/{id}/cloture`) : `rentree` → `close` quand le bilan pédagogique est terminé, le coût réel saisi et le solde traité ; porteur, direction ou comptabilité. Plus rien ne change ensuite.
- **Lecture** (`GET /voyages/{id}/bilan`) : le porteur voit le bilan pédagogique et l'état ; les **chiffres** (coût, recettes, solde) ne sont rendus qu'à la comptabilité et à la direction.

## 2. Reste de V11 (non fait)

Remboursement effectif de l'excédent par payeur au prorata et au-delà du seuil S-162 (socle 25, P7) ; imputation analytique « séjour » et dépôt du dossier comptable à la GED (socle 48 / 7) ; coût réel tiré des factures fournisseurs (socle 48) ; photos consenties et pièces du bilan pédagogique ; destruction programmée (V15).

## 3. Compteurs

`Action::TOUTES` inchangé. Tables avec RLS : base ENT **+ 2** (`ent_sortie_bilan`, `ent_sortie_bilan_decision`). Aucun fichier de routes ajouté. `MIGRATION_TAG` inchangé (737 < 6429). Migration 737 en fin de tableau (règle 38).

## 4. Tests

`tests_voyages_v11.rs` : déficit (rien avant le retour, tiers refusé, texte vide, coût réel réservé à la comptabilité, chiffres masqués au porteur, décisions incohérentes ou par le mauvais acteur refusées, une seule décision, ajout seul, clôture puis plus rien) ; excédent (affectation sans motif refusée, remboursé, clôture) ; solde nul sans décision.
