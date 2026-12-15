# Socle 38, lot EX5 (version allégée) : décisions d'aménagement et mesures appliquées — livraison

Conception : `38_EXAMENS.md` §9, §24 ; R-EX9, R-EX11, R-EX13 ; Q-EX5.

## Ce qui est fait
**Migration 2764** : `ent_exa_amenagement_decision`, `ent_exa_amenagement_mesure`, `ent_exa_mesure_application` (RLS, gardes SQL).
- **Décisions** (EXA-150, 151) : autorité, date, validité, session visée ; plusieurs mesures par décision, accordées ou refusées ; une décision plus récente en **remplace** une autre pour le même élève. Majoration de temps exigée et bornée au tiers (R-EX9), pause bornée en minutes, aucune valeur pour les mesures sans paramètre. Aucune pièce médicale (R-EX11). Mesures insert-only.
- **Recours** (EXA-152) : dépôt puis issue (maintenue, modifiée, annulée) ; une décision annulée ne s'applique plus.
- **Application aux candidats** (EXA-155, R-EX13) : pour une épreuve prévue, la décision en vigueur la plus récente de l'élève prévaut ; à défaut, les mesures du PAP/PPS portant sur les examens. Calcul rejouable, au jour local de l'épreuve.
- **Placement** : une mesure « salle à part » place le candidat dans une salle « à part » ; l'heure de fin de salle suit la majoration ; le contrôle du plan signale `mesure_salle_non_servie` et `mesure_temps_non_servie`.
- Événements `amenagements.decision_enregistree`, `examens.mesures_appliquees`.

**Droits** : `examens.session_gerer`. **Routes** : 5 (`/examens/amenagements/decisions`, `/examens/eleves/{id}/amenagements/decisions`, `…/{id}/recours`, `/examens/epreuves/{id}/mesures/application`, `/examens/epreuves/{id}/mesures`).

## Choix par défaut (D-069)
1. Pas de demande d'aménagement côté famille ni de workflow d'instruction (EX5 complet) : seules les décisions rendues sont enregistrées.
2. Le secrétaire, l'ordinateur et la salle de repos sont portés comme mesures ; leur planification (personnes, matériel) vient avec EX4 et la réservation de salles.
3. Un élève ne voit jamais ses mesures sur le plan ou la convocation (R-EX12, R-EX32).
