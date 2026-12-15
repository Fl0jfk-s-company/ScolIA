# Socle 38, lot EX8 (allégé) : copies, répartition, anonymat — livraison

Conception : `38_EXAMENS.md` §11.3 ; EXA-234, 251, 253, 255, 257.

## Ce qui est fait
**Migration 2767** : `ent_exa_copie`, `ent_exa_anonymat_levee` (RLS, gardes SQL).
- **Ouverture** des copies des candidats qui ont rendu la leur à l'émargement (idempotente) ; **numéro d'anonymat** à six chiffres, unique par épreuve, si l'épreuve est anonyme, figé. **Comptage par salle** (EXA-234).
- **Répartition** (EXA-251) équilibrée entre correcteurs du personnel, charge existante comprise ; réaffectation tant que la copie n'est pas corrigée.
- **Correcteur** (EXA-253) : ne voit que ses copies, par numéro ; **jamais l'identité** avant la levée. Il déclare « corrigée ».
- **Levée de l'anonymat** (EXA-255) : gestion, une fois, seulement si toutes les copies non perdues sont corrigées (garde SQL) ; avant, même la gestion ne voit pas la correspondance. **Copie perdue** (EXA-257) : définitif.
- **Aucune note** n'est stockée : les notes restent au socle 21.
- Événements `examens.copies_reparties`, `.anonymat_leve`, `.copie_perdue`.

**Routes** : 8.

## Choix par défaut (D-069)
Non faits, lots suivants : création de l'évaluation commune et des évaluations par cours au 21 (EXA-250), « ne pas corriger ses propres élèves » (règle d'établissement), double correction, numérisation, statistiques et harmonisation, écarts avec le contrôle continu, simulation du DNB.
