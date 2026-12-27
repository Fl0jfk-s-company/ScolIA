-- 7753 — Socle 51, lot PBA10 (R-PBA25) : un atelier (groupe de la structure ou activité périscolaire) est déclaré « à travaux
-- réglementés » et rattaché à la dérogation qui le couvre. L'inscription d'un mineur y est alors contrôlée (dérogation valide,
-- avis d'aptitude, formation à la sécurité, encadrant). Additive et rejouable ; aucune donnée de santé.

CREATE UNIQUE INDEX IF NOT EXISTS ent_groupe_etab_id_uq ON public.ent_groupe (etablissement_id, id);

CREATE TABLE IF NOT EXISTS public.ent_atelier_reglemente (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    derogation_id UUID NOT NULL,
    groupe_id UUID,
    activite_id UUID,
    cree_par_user_id UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    retire_le TIMESTAMPTZ,
    CONSTRAINT ent_atelier_reglemente_cible_chk CHECK ((groupe_id IS NULL) <> (activite_id IS NULL)),
    CONSTRAINT ent_atelier_reglemente_derogation_fk FOREIGN KEY (etablissement_id, derogation_id)
        REFERENCES public.ent_derogation_travaux (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_atelier_reglemente_groupe_fk FOREIGN KEY (etablissement_id, groupe_id)
        REFERENCES public.ent_groupe (etablissement_id, id) ON DELETE CASCADE,
    CONSTRAINT ent_atelier_reglemente_activite_fk FOREIGN KEY (etablissement_id, activite_id)
        REFERENCES public.ent_per_activite (etablissement_id, id) ON DELETE CASCADE
);
CREATE UNIQUE INDEX IF NOT EXISTS ent_atelier_reglemente_groupe_uq ON public.ent_atelier_reglemente (etablissement_id, groupe_id)
    WHERE retire_le IS NULL AND groupe_id IS NOT NULL;
CREATE UNIQUE INDEX IF NOT EXISTS ent_atelier_reglemente_activite_uq ON public.ent_atelier_reglemente (etablissement_id, activite_id)
    WHERE retire_le IS NULL AND activite_id IS NOT NULL;

SELECT ent_rls_poser(ARRAY['ent_atelier_reglemente']);
