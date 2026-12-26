-- 3081 — Socle 49 (paie) : traitement « sans_retenue » d'une nature d'absence (congé payé, absence sans incidence : salaire
-- maintenu). Le traitement `conge` de 3067 retenait le salaire sans verser d'indemnité : les lignes existantes restent lisibles,
-- mais le calcul les refuse tant qu'elles ne sont pas reliées à un autre traitement (aucune réécriture silencieuse). Rejouable.

ALTER TABLE public.ent_paie_absence_liaison DROP CONSTRAINT IF EXISTS ent_paie_absence_liaison_traitement_check;
ALTER TABLE public.ent_paie_absence_liaison ADD CONSTRAINT ent_paie_absence_liaison_traitement_check
    CHECK (traitement IN ('non_remuneree', 'arret', 'conge', 'sans_retenue'));
