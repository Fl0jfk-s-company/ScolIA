-- 8354 — Socle 35 IN4 (INC-187, INC-188, R-INC32) : accompagnant remplaçant avec un accès qui s'éteint tout seul.
-- `fin_prevue` : dernier jour du remplacement ; au-delà, ni accès ni écriture. `remplace_id` : l'accompagnement remplacé, dont la
-- fin emporte celle du remplacement. Additive et rejouable.
ALTER TABLE public.ent_inc_accompagnement ADD COLUMN IF NOT EXISTS fin_prevue DATE;
ALTER TABLE public.ent_inc_accompagnement ADD COLUMN IF NOT EXISTS remplace_id UUID;
ALTER TABLE public.ent_inc_accompagnement DROP CONSTRAINT IF EXISTS ent_inc_accompagnement_fin_prevue_chk;
ALTER TABLE public.ent_inc_accompagnement ADD CONSTRAINT ent_inc_accompagnement_fin_prevue_chk CHECK (fin_prevue IS NULL OR fin_prevue >= du);
ALTER TABLE public.ent_inc_accompagnement DROP CONSTRAINT IF EXISTS ent_inc_accompagnement_remplace_fk;
ALTER TABLE public.ent_inc_accompagnement ADD CONSTRAINT ent_inc_accompagnement_remplace_fk
    FOREIGN KEY (etablissement_id, remplace_id) REFERENCES public.ent_inc_accompagnement (etablissement_id, id) ON DELETE RESTRICT;

CREATE OR REPLACE FUNCTION public.ent_inc_accompagnement_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP = 'DELETE' OR OLD.au IS NOT NULL
       OR NEW.id IS DISTINCT FROM OLD.id OR NEW.etablissement_id IS DISTINCT FROM OLD.etablissement_id
       OR NEW.eleve_id IS DISTINCT FROM OLD.eleve_id OR NEW.agent_id IS DISTINCT FROM OLD.agent_id
       OR NEW.type IS DISTINCT FROM OLD.type OR NEW.minutes_notifiees IS DISTINCT FROM OLD.minutes_notifiees
       OR NEW.du IS DISTINCT FROM OLD.du OR NEW.temporaire IS DISTINCT FROM OLD.temporaire
       OR NEW.cree_par IS DISTINCT FROM OLD.cree_par OR NEW.cree_le IS DISTINCT FROM OLD.cree_le
       OR NEW.fin_prevue IS DISTINCT FROM OLD.fin_prevue OR NEW.remplace_id IS DISTINCT FROM OLD.remplace_id THEN
        RAISE EXCEPTION 'ent_inc_accompagnement : seule la fin s''écrit, une fois' USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;
