-- 7592 — Socle 33, lots VI4 et VI5 : sous-groupes, sondage, support montré, participants mis à part (délégués).
ALTER TABLE public.ent_visio_session ADD COLUMN IF NOT EXISTS support_element_id UUID;

CREATE TABLE IF NOT EXISTS public.ent_visio_sous_groupe (
    id                UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    etablissement_id  UUID NOT NULL,
    session_id        UUID NOT NULL,
    rang              SMALLINT NOT NULL,
    cle_media         UUID NOT NULL DEFAULT gen_random_uuid(),
    debut             TIMESTAMPTZ NOT NULL,
    fin_prevue        TIMESTAMPTZ NOT NULL,
    fin               TIMESTAMPTZ,
    CONSTRAINT ent_visio_sous_groupe_rang_chk CHECK (rang BETWEEN 1 AND 30),
    CONSTRAINT ent_visio_sous_groupe_dates_chk CHECK (fin_prevue > debut),
    CONSTRAINT ent_visio_sous_groupe_session_fkey FOREIGN KEY (etablissement_id, session_id)
        REFERENCES public.ent_visio_session (etablissement_id, id) ON DELETE CASCADE,
    CONSTRAINT ent_visio_sous_groupe_etab_id_uniq UNIQUE (etablissement_id, id)
);
CREATE INDEX IF NOT EXISTS ent_visio_sous_groupe_idx ON public.ent_visio_sous_groupe (etablissement_id, session_id);
CREATE TABLE IF NOT EXISTS public.ent_visio_sous_groupe_membre (
    etablissement_id  UUID NOT NULL,
    sous_groupe_id    UUID NOT NULL,
    personne_id       UUID NOT NULL,
    created_at        TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (etablissement_id, sous_groupe_id, personne_id),
    CONSTRAINT ent_visio_sous_groupe_membre_fkey FOREIGN KEY (etablissement_id, sous_groupe_id)
        REFERENCES public.ent_visio_sous_groupe (etablissement_id, id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS public.ent_visio_sondage (
    id                UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    etablissement_id  UUID NOT NULL,
    session_id        UUID NOT NULL,
    question          TEXT NOT NULL,
    nominatif         BOOLEAN NOT NULL DEFAULT false,
    ouvert_le         TIMESTAMPTZ NOT NULL,
    clos_le           TIMESTAMPTZ,
    CONSTRAINT ent_visio_sondage_question_chk CHECK (char_length(question) BETWEEN 1 AND 200),
    CONSTRAINT ent_visio_sondage_session_fkey FOREIGN KEY (etablissement_id, session_id)
        REFERENCES public.ent_visio_session (etablissement_id, id) ON DELETE CASCADE,
    CONSTRAINT ent_visio_sondage_etab_id_uniq UNIQUE (etablissement_id, id)
);
CREATE TABLE IF NOT EXISTS public.ent_visio_sondage_option (
    etablissement_id  UUID NOT NULL,
    sondage_id        UUID NOT NULL,
    rang              SMALLINT NOT NULL,
    libelle           TEXT NOT NULL,
    created_at        TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (etablissement_id, sondage_id, rang),
    CONSTRAINT ent_visio_sondage_option_chk CHECK (rang BETWEEN 1 AND 6 AND char_length(libelle) BETWEEN 1 AND 80),
    CONSTRAINT ent_visio_sondage_option_fkey FOREIGN KEY (etablissement_id, sondage_id)
        REFERENCES public.ent_visio_sondage (etablissement_id, id) ON DELETE CASCADE
);
CREATE TABLE IF NOT EXISTS public.ent_visio_sondage_reponse (
    etablissement_id  UUID NOT NULL,
    sondage_id        UUID NOT NULL,
    personne_id       UUID NOT NULL,
    rang              SMALLINT NOT NULL,
    created_at        TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (etablissement_id, sondage_id, personne_id),
    CONSTRAINT ent_visio_sondage_reponse_fkey FOREIGN KEY (etablissement_id, sondage_id, rang)
        REFERENCES public.ent_visio_sondage_option (etablissement_id, sondage_id, rang) ON DELETE CASCADE
);

SELECT ent_rls_poser(ARRAY['ent_visio_sous_groupe', 'ent_visio_sous_groupe_membre', 'ent_visio_sondage',
                           'ent_visio_sondage_option', 'ent_visio_sondage_reponse']);
