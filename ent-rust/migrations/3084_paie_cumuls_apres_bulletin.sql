-- 3084 — Socle 49 (paie) : les cumuls APRÈS le bulletin se conservent avec lui (genre « cumul_apres »), pour relire un bulletin
-- validé depuis ses lignes enregistrées, sans le recalculer. Additive (élargit une liste fermée) et rejouable.

ALTER TABLE public.ent_paie_bulletin_variable DROP CONSTRAINT IF EXISTS ent_paie_bulletin_variable_genre_check;
ALTER TABLE public.ent_paie_bulletin_variable ADD CONSTRAINT ent_paie_bulletin_variable_genre_check
    CHECK (genre IN ('absence', 'heures_sup', 'heures_compl', 'prime', 'cumul_avant', 'cumul_apres'));
