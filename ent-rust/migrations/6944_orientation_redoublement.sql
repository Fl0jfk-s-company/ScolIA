-- 6944 — Socle 23 §9.5 : dossier de redoublement (dispositif d'accompagnement, accord du DASEN pour un second redoublement).
-- Additive et rejouable.

CREATE TABLE IF NOT EXISTS public.orn_redoublement (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    fiche_id UUID NOT NULL,
    accompagnement TEXT NOT NULL CHECK (length(btrim(accompagnement)) BETWEEN 3 AND 2000),
    -- Accord du DASEN, rangé au dossier de l'élève (second redoublement au collège).
    document_id UUID,
    saisi_par UUID NOT NULL REFERENCES public.ent_user (id),
    saisi_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT orn_redoublement_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT orn_redoublement_fiche_uq UNIQUE (etablissement_id, fiche_id),
    CONSTRAINT orn_redoublement_fiche_fk FOREIGN KEY (etablissement_id, fiche_id)
        REFERENCES public.orn_fiche (etablissement_id, id) ON DELETE RESTRICT
);
SELECT ent_rls_poser(ARRAY['orn_redoublement']);
