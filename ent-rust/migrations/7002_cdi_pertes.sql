-- 7002 — Socle 45 (CDI), lot BIB7 sans la facturation : constats de perte ou de dégradation et leur issue
-- (`45_CDI.md` §10.6, CDI-174, 177, 178, 179, 180). La facturation au socle 24 n'est pas couverte. Additive et rejouable.

CREATE TABLE IF NOT EXISTS public.ent_cdi_perte (
    id                UUID PRIMARY KEY,
    etablissement_id  UUID NOT NULL,
    exemplaire_id     UUID NOT NULL,
    pret_id           UUID,
    nature            TEXT NOT NULL,
    note              TEXT NOT NULL DEFAULT '',
    constate_le       TIMESTAMPTZ NOT NULL DEFAULT now(),
    constate_par      UUID,
    issue             TEXT,
    issue_motif       TEXT,
    issue_le          TIMESTAMPTZ,
    issue_par         UUID,
    CONSTRAINT ent_cdi_perte_nature_chk CHECK (nature IN ('perte', 'degradation')),
    CONSTRAINT ent_cdi_perte_issue_chk CHECK (issue IS NULL OR issue IN ('remplace', 'retrouve', 'remise', 'sans_suite', 'repare')),
    CONSTRAINT ent_cdi_perte_cloture_chk CHECK ((issue IS NULL) = (issue_le IS NULL)),
    CONSTRAINT ent_cdi_perte_note_chk CHECK (char_length(note) <= 500),
    CONSTRAINT ent_cdi_perte_exemplaire_fkey FOREIGN KEY (etablissement_id, exemplaire_id)
        REFERENCES public.ent_exemplaire (etablissement_id, id),
    CONSTRAINT ent_cdi_perte_pret_fkey FOREIGN KEY (etablissement_id, pret_id)
        REFERENCES public.ent_pret (etablissement_id, id)
);
CREATE UNIQUE INDEX IF NOT EXISTS ent_cdi_perte_ouverte_uniq ON public.ent_cdi_perte (etablissement_id, exemplaire_id) WHERE issue IS NULL;

SELECT ent_rls_poser(ARRAY['ent_cdi_perte']);
