-- Socle 43, lot P2 (suite) : suppléance. La séance garde son responsable d'origine (celui de l'activité) ; un agent
-- remplaçant peut être posé pour une séance à venir (socle 15 : l'agent existe dans l'établissement). Le suppléant
-- peut faire l'appel et la remise de cette séance seulement.

ALTER TABLE public.ent_per_seance ADD COLUMN IF NOT EXISTS suppleant_agent_id UUID;
ALTER TABLE public.ent_per_seance ADD COLUMN IF NOT EXISTS suppleant_pose_par UUID;
ALTER TABLE public.ent_per_seance ADD COLUMN IF NOT EXISTS suppleant_pose_le TIMESTAMPTZ;
ALTER TABLE public.ent_per_seance DROP CONSTRAINT IF EXISTS ent_per_seance_suppleant_fk;
ALTER TABLE public.ent_per_seance ADD CONSTRAINT ent_per_seance_suppleant_fk
    FOREIGN KEY (etablissement_id, suppleant_agent_id) REFERENCES public.ent_agent (etablissement_id, id);
