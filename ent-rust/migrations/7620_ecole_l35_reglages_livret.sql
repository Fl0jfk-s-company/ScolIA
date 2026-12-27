-- 7620 — Socle 50 (premier degré), suite L35 : heures limites de l'appel réglables par école (tableau de l'école) et
-- période « bilan de fin de cycle » (BF) au livret. Additive et rejouable.

ALTER TABLE public.ent_ecole_profil
    ADD COLUMN IF NOT EXISTS heure_limite_matin TIME NOT NULL DEFAULT '09:30';
ALTER TABLE public.ent_ecole_profil
    ADD COLUMN IF NOT EXISTS heure_limite_apres_midi TIME NOT NULL DEFAULT '14:30';

ALTER TABLE public.ent_ecole_livret_position DROP CONSTRAINT IF EXISTS ent_ecole_lp_periode_chk;
ALTER TABLE public.ent_ecole_livret_position ADD CONSTRAINT ent_ecole_lp_periode_chk
    CHECK (periode IN ('T1', 'T2', 'T3', 'S1', 'S2', 'BF'));
ALTER TABLE public.ent_ecole_livret_periode DROP CONSTRAINT IF EXISTS ent_ecole_lper_periode_chk;
ALTER TABLE public.ent_ecole_livret_periode ADD CONSTRAINT ent_ecole_lper_periode_chk
    CHECK (periode IN ('T1', 'T2', 'T3', 'S1', 'S2', 'BF'));
