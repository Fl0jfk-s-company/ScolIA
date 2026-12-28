-- 7510 — Socle 34 S12 / socle 35 (MIG-3, MIG-5, MIG-6) : reprise de l'ancien suivi d'accompagnement (tables 212)
-- vers les écrans de l'inclusion. Additive et rejouable.
--
-- `ent_inc_reprise` : une ligne par élément repris (dispositif, affectation d'AESH, réunion) ; l'unicité de la source
-- rend la reprise idempotente. Les tables d'origine ne sont ni modifiées ni vidées par la reprise. Aucun contenu.
-- La source `aesh` sert aussi à tenir en regard l'affectation d'AESH que les modules anciens lisent encore
-- (`ent_aesh_affectation`) et l'accompagnement du socle 35. Ajout seul.

CREATE TABLE IF NOT EXISTS public.ent_inc_reprise (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    source TEXT NOT NULL CHECK (source IN ('dispositif', 'aesh', 'reunion')),
    source_id UUID NOT NULL,
    cible_id UUID NOT NULL,
    eleve_id UUID NOT NULL,
    par UUID NOT NULL,
    le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_inc_reprise_source_uq UNIQUE (etablissement_id, source, source_id),
    CONSTRAINT ent_inc_reprise_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_inc_reprise_cible_idx ON public.ent_inc_reprise (etablissement_id, source, cible_id);
DROP TRIGGER IF EXISTS ent_inc_reprise_ajout_seul_trg ON public.ent_inc_reprise;
CREATE TRIGGER ent_inc_reprise_ajout_seul_trg BEFORE UPDATE OR DELETE ON public.ent_inc_reprise
    FOR EACH ROW EXECUTE FUNCTION public.ent_inc_ajout_seul();

SELECT public.ent_rls_poser(ARRAY['ent_inc_reprise']);
