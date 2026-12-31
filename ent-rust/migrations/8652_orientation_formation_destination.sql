-- Socle 37, lot OR5 (suite) : correspondance entre une formation cible Affelnet et une destination du catalogue des fiches de
-- dialogue (socle 23), pour préparer les vœux depuis les vœux définitifs et signaler un écart avec la décision (R-OR11).
-- Additive et rejouable.
ALTER TABLE public.ent_ori_formation_cible ADD COLUMN IF NOT EXISTS destination_id UUID;
ALTER TABLE public.ent_ori_formation_cible DROP CONSTRAINT IF EXISTS ent_ori_formation_cible_destination_fk;
ALTER TABLE public.ent_ori_formation_cible ADD CONSTRAINT ent_ori_formation_cible_destination_fk
    FOREIGN KEY (etablissement_id, destination_id) REFERENCES public.orn_destination (etablissement_id, id) ON DELETE RESTRICT;
CREATE INDEX IF NOT EXISTS ent_ori_formation_cible_destination_idx
    ON public.ent_ori_formation_cible (etablissement_id, destination_id) WHERE destination_id IS NOT NULL;
