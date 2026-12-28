-- Socle 12 (AS11), trace des exports d'assiduité — migration 7833.
-- Qui a sorti quel fichier, sur quelle période, avec combien de lignes. Jamais le contenu. Ajout seul.
-- Additive et rejouable (E8).

CREATE TABLE IF NOT EXISTS public.ent_asd_export_trace (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    nature TEXT NOT NULL CHECK (nature IN ('registre', 'employeur', 'boursiers')),
    du DATE,
    au DATE,
    eleve_id UUID,
    classe TEXT CHECK (char_length(classe) <= 60),
    lignes INTEGER NOT NULL CHECK (lignes >= 0),
    exporte_par UUID NOT NULL REFERENCES public.ent_user (id),
    exporte_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_asd_export_trace_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id)
);
CREATE INDEX IF NOT EXISTS ent_asd_export_trace_idx
    ON public.ent_asd_export_trace (etablissement_id, exporte_le DESC);

CREATE OR REPLACE FUNCTION public.ent_asd_export_trace_garde() RETURNS trigger
LANGUAGE plpgsql SET search_path = public, pg_temp AS $$
BEGIN
    RAISE EXCEPTION 'la trace des exports est en ajout seul' USING ERRCODE = 'check_violation';
END $$;
DROP TRIGGER IF EXISTS ent_asd_export_trace_garde_ligne ON public.ent_asd_export_trace;
CREATE TRIGGER ent_asd_export_trace_garde_ligne BEFORE UPDATE ON public.ent_asd_export_trace
    FOR EACH ROW EXECUTE FUNCTION public.ent_asd_export_trace_garde();

SELECT public.ent_rls_poser(ARRAY['ent_asd_export_trace']);
