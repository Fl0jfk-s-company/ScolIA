-- 8354 — Socle 35 IN4 (INC-187, INC-188, R-INC32) : accompagnant remplaçant avec un accès qui s'éteint tout seul.
-- `fin_prevue` : dernier jour du remplacement ; au-delà, ni accès ni écriture. Additive et rejouable.
ALTER TABLE public.ent_inc_accompagnement ADD COLUMN IF NOT EXISTS fin_prevue DATE;
ALTER TABLE public.ent_inc_accompagnement DROP CONSTRAINT IF EXISTS ent_inc_accompagnement_fin_prevue_chk;
ALTER TABLE public.ent_inc_accompagnement ADD CONSTRAINT ent_inc_accompagnement_fin_prevue_chk CHECK (fin_prevue IS NULL OR fin_prevue >= du);
