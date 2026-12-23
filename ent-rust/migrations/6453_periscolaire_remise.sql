-- Socle 43, lot P2 (suite) : remise de l'élève en fin de garderie. Un fait figé par séance et par élève : à qui
-- l'enfant a été remis, par qui. La personne doit être autorisée aujourd'hui (socle 4 : titulaire, personne
-- autorisée à récupérer, aucune interdiction) ; le contrôle est fait par le serveur, la table n'en garde que la trace.

CREATE TABLE IF NOT EXISTS public.ent_per_remise (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    seance_id UUID NOT NULL,
    eleve_id UUID NOT NULL,
    personne_id UUID NOT NULL,
    relation TEXT NOT NULL CHECK (length(btrim(relation)) BETWEEN 1 AND 80),
    remis_par UUID NOT NULL,
    remis_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_per_remise_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_per_remise_eleve_uq UNIQUE (etablissement_id, seance_id, eleve_id),
    CONSTRAINT ent_per_remise_seance_fk FOREIGN KEY (etablissement_id, seance_id)
        REFERENCES public.ent_per_seance (etablissement_id, id),
    CONSTRAINT ent_per_remise_personne_fk FOREIGN KEY (etablissement_id, personne_id)
        REFERENCES public.ent_personne (etablissement_id, id)
);

CREATE OR REPLACE FUNCTION public.ent_per_remise_fige() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    RAISE EXCEPTION 'ent_per_remise : une remise enregistrée ne se modifie ni ne se supprime' USING ERRCODE = '23514';
END;
$$;
DROP TRIGGER IF EXISTS ent_per_remise_fige_trg ON public.ent_per_remise;
CREATE TRIGGER ent_per_remise_fige_trg BEFORE UPDATE OR DELETE ON public.ent_per_remise
    FOR EACH ROW EXECUTE FUNCTION public.ent_per_remise_fige();

SELECT public.ent_rls_poser(ARRAY['ent_per_remise']);
