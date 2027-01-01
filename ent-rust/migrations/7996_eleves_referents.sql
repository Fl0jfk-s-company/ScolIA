-- Socle 46, DEM4 (IVD-174, IVD-302) : éco-délégués, délégués d'internat et ambassadeurs, désignés sans scrutin (pas de règle
-- nationale). Un éco-délégué porte la classe de l'élève au jour de sa désignation.
CREATE TABLE IF NOT EXISTS public.ent_referent_eleve (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    annee_id UUID NOT NULL,
    nature TEXT NOT NULL CHECK (nature IN ('eco_delegue', 'delegue_internat', 'ambassadeur')),
    eleve_id UUID NOT NULL,
    classe_id UUID,
    designe_le DATE NOT NULL,
    designe_par UUID NOT NULL,
    retire_le DATE,
    CONSTRAINT ent_referent_eleve_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id) ON DELETE RESTRICT
);
CREATE UNIQUE INDEX IF NOT EXISTS ent_referent_eleve_actif_uq
    ON public.ent_referent_eleve (etablissement_id, annee_id, nature, eleve_id) WHERE retire_le IS NULL;
SELECT ent_rls_poser(ARRAY['ent_referent_eleve']);
