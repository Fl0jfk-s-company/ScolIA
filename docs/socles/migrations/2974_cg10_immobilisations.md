### Socle 48, lot CG10 (2026-12-11)
**2974** `cg10_immobilisations` (subventions, biens en valeur, amortissements proposés, quotes-parts de subvention virées au résultat, fonds dédiés ; gardes : comptes de classe 2 et 28 de l'entité, plan figé dès qu'une dotation est proposée, sortie enregistrée une seule fois, aucun bien ni aucune subvention supprimés, dotations et quotes-parts en ajout seul, fonds dédiés réservés aux subventions de fonctionnement ; gestes immobilisations ajoutés à la liste fermée du journal **en relisant la liste courante de la contrainte**, sans retirer ceux d'autres lots). **Fin de tableau** de `migrate.rs` (règle 38). Compteurs (règle 28) : **+5 tables avec RLS** (`ent_cg_subvention`, `ent_cg_immobilisation`, `ent_cg_amortissement`, `ent_cg_subvention_reprise`, `ent_cg_fonds_dedie` ; `tests_rls.rs`), registre des données **+5** (domaine `comptabilite`). Additive et rejouable.

## Annulation d'une dotation (contre-revue du 22 décembre)

Une dotation (ou une quote-part de subvention) s'annule une fois, avec motif et auteur : écriture en brouillard supprimée,
écriture validée contrepassée. La ligne reste en trace ; l'unicité par exercice ne porte que sur les lignes non annulées. Un bien
sans dotation en vigueur se corrige (coût, mise en service, durée).
