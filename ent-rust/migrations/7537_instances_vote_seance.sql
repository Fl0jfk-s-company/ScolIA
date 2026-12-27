-- 7537 — Socle 46, lot DEM11 : vote de séance sur tablette ou à distance. ÉTEINT PAR DÉFAUT (variable de
-- plateforme ENT_VOTE_SEANCE, décision de Florian attendue). En vote secret, aucun bulletin ne porte de mandat.

CREATE TABLE IF NOT EXISTS public.ent_seance_scrutin (
    id                UUID PRIMARY KEY,
    etablissement_id  UUID NOT NULL,
    seance_id         UUID NOT NULL,
    point_id          UUID NOT NULL,
    secret            BOOLEAN NOT NULL,
    etat              TEXT NOT NULL DEFAULT 'ouvert' CHECK (etat IN ('ouvert', 'clos', 'annule')),
    ouvert_par        UUID NOT NULL,
    ouvert_le         TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_seance_scrutin_etab_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_seance_scrutin_seance_fk FOREIGN KEY (etablissement_id, seance_id)
        REFERENCES public.ent_seance (etablissement_id, id) ON DELETE RESTRICT
);
CREATE UNIQUE INDEX IF NOT EXISTS ent_seance_scrutin_ouvert_uq ON public.ent_seance_scrutin (etablissement_id, point_id) WHERE etat <> 'annule';

CREATE TABLE IF NOT EXISTS public.ent_seance_scrutin_emargement (
    etablissement_id  UUID NOT NULL,
    scrutin_id        UUID NOT NULL,
    mandat_id         UUID NOT NULL,
    cree_le           TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (scrutin_id, mandat_id),
    CONSTRAINT ent_seance_scrutin_emargement_fk FOREIGN KEY (etablissement_id, scrutin_id)
        REFERENCES public.ent_seance_scrutin (etablissement_id, id) ON DELETE CASCADE,
    CONSTRAINT ent_seance_scrutin_emargement_mandat_fk FOREIGN KEY (etablissement_id, mandat_id)
        REFERENCES public.ent_mandat (etablissement_id, id) ON DELETE RESTRICT
);

CREATE TABLE IF NOT EXISTS public.ent_seance_scrutin_bulletin (
    id                UUID PRIMARY KEY,
    etablissement_id  UUID NOT NULL,
    scrutin_id        UUID NOT NULL,
    choix             TEXT NOT NULL CHECK (choix IN ('pour', 'contre', 'abstention', 'refus')),
    mandat_id         UUID,
    CONSTRAINT ent_seance_scrutin_bulletin_fk FOREIGN KEY (etablissement_id, scrutin_id)
        REFERENCES public.ent_seance_scrutin (etablissement_id, id) ON DELETE CASCADE
);

SELECT ent_rls_poser(ARRAY['ent_seance_scrutin', 'ent_seance_scrutin_emargement', 'ent_seance_scrutin_bulletin']);
