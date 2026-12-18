# Socle 38, lot EX3 : salles, placement, contrôle du plan — livraison

Partie d'`origin/ENT` après EX1 et EX2, le 2026-12-04. Conception : `38_EXAMENS.md` §8, §20.3 ; Q-EX5, R-EX8, R-EX12, R-EX32.

## Ce qui est fait
**Migration 2762** : `ent_exa_salle`, `ent_exa_place`, `ent_exa_voisin_separe` (RLS, gardes SQL).
- **Salles d'épreuve** (EXA-140, 141) : une salle du socle 5 par épreuve, capacité d'examen (par défaut la moitié de la capacité ordinaire, S38-01 ; une salle sans capacité connue exige une valeur), responsable, heure de fin de salle (jamais avant la fin de l'épreuve), salle « à part » jamais remplie automatiquement. La capacité ne passe pas sous les places occupées ; une salle qui porte des places ne se retire pas.
- **Moteur de placement** (`examens_placement.rs`, pur et déterministe, 6 tests unitaires) : **mélange des classes** (tour de rôle), **ordre alphabétique** dans la salle, tables numérotées en sautant les tables verrouillées, **voisins séparés** par échange à l'intérieur de la salle (les paires irréparables sont signalées).
- **Placement** (EXA-142 à 145) : proposition en lecture seule ; application qui remplace les places non verrouillées (rejouable) ; placement à la main qui **verrouille** ; libération. Un candidat retiré ou exempté perd sa place (déclencheur). Une épreuve annulée n'accepte plus de place, même en SQL direct.
- **Contrôle du plan** (EXA-133, R-EX8, partiel) : aucune salle, candidat sans place, salle sans responsable, capacité dépassée, voisins adjacents. « Tout est prêt » = liste vide.
- **Affichage** (R-EX12, R-EX32) : nom, salle, table, jamais une mesure ; le libellé est celui de la salle du socle 5.
- Événement `examens.placement_maj`.

**Droits** : `examens.session_gerer`. **Routes** : 11 sous `/examens/epreuves/{id}/salles|placement|places|controle`, `/examens/salles`, `/examens/candidats/{id}/place`, `/examens/sessions/{id}/voisins`.

## Choix par défaut (D-069)
1. Le contrôle ne couvre pas encore les mesures d'aménagement (tiers-temps, salle à part, secrétaire) ni l'heure de fin de salle par candidat : elles arrivent avec EX5 (migration 2764).
2. Le contrôle de publication sur **toutes les sessions d'un même créneau** (M38-01) et les réservations de salles (socle 19) viendront avec la publication des convocations (EX6).
3. Les surveillances (responsable de salle seul pour l'instant) viennent avec EX4.
4. Plan de salle en grille et étiquettes d'anonymat : écrans et EX8.
