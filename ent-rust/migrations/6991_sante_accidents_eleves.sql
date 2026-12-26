-- Socle 34 (santé) : registre des accidents d'élèves. Ajout seul : une correction ou une annulation est une nouvelle
-- version, la dernière fait foi, l'historique reste. Premiers soins et suites par codes (aucun texte médical) ;
-- circonstances, témoins et complément des suites sont scellés par le service. Additive et rejouable.

CREATE TABLE IF NOT EXISTS public.ent_san_accident (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    accident_id UUID NOT NULL,
    version INTEGER NOT NULL CHECK (version >= 1),
    eleve_id UUID NOT NULL,
    survenu_le TIMESTAMPTZ NOT NULL,
    lieu TEXT NOT NULL CHECK (length(btrim(lieu)) BETWEEN 2 AND 120),
    circonstances TEXT NOT NULL,
    soins TEXT[] NOT NULL CHECK (cardinality(soins) <= 10),
    temoins TEXT NOT NULL DEFAULT '',
    suite TEXT NOT NULL CHECK (suite IN ('en_classe', 'retour_domicile', 'medecin', 'hopital', 'a_preciser')),
    complement TEXT NOT NULL DEFAULT '',
    declaration TEXT NOT NULL CHECK (declaration IN ('a_faire', 'faite', 'sans_objet')),
    declaration_le DATE,
    declaration_reference TEXT CHECK (declaration_reference IS NULL OR length(declaration_reference) <= 80),
    annule BOOLEAN NOT NULL DEFAULT false,
    saisi_par UUID NOT NULL,
    saisi_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_san_accident_version_uq UNIQUE (etablissement_id, accident_id, version),
    CONSTRAINT ent_san_accident_declaration_chk CHECK ((declaration = 'faite') = (declaration_le IS NOT NULL)),
    CONSTRAINT ent_san_accident_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_san_accident_date_idx ON public.ent_san_accident (etablissement_id, survenu_le DESC);
DROP TRIGGER IF EXISTS ent_san_accident_ajout_seul_trg ON public.ent_san_accident;
CREATE TRIGGER ent_san_accident_ajout_seul_trg BEFORE UPDATE OR DELETE ON public.ent_san_accident
    FOR EACH ROW EXECUTE FUNCTION public.ent_san_ajout_seul();

SELECT public.ent_rls_poser(ARRAY['ent_san_accident']);
