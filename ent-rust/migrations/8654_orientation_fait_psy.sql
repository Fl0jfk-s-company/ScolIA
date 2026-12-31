-- 8654 — Socle 37, ORI-161 / R-OR21 : la psychologue choisit de partager au fil de parcours un fait d'entretien
-- (« entretien tenu le … »), sans aucun contenu. Son dossier reste au socle 36. Par défaut rien n'est partagé ;
-- la famille ne le voit que si la psychologue le coche. Additive et rejouable ; RLS ; aucune colonne JSON.
CREATE TABLE IF NOT EXISTS public.ent_ori_fait_psy (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    eleve_id UUID NOT NULL,
    tenu_le DATE NOT NULL,
    avec_famille BOOLEAN NOT NULL DEFAULT false,
    saisi_par UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    retire_le TIMESTAMPTZ,
    CONSTRAINT ent_ori_fait_psy_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_ori_fait_psy_eleve_fk FOREIGN KEY (eleve_id, etablissement_id)
        REFERENCES public.ent_eleve (id, etablissement_id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_ori_fait_psy_eleve_idx ON public.ent_ori_fait_psy (etablissement_id, eleve_id);
SELECT public.ent_rls_poser(ARRAY['ent_ori_fait_psy']);
