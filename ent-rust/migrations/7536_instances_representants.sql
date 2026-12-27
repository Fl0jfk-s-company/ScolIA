-- 7536 — Socle 46, lot DEM7 : boîte des représentants des parents (d'une classe ou de l'établissement) et
-- publications. Fils à part de la messagerie : entre une famille et des élus, ni le personnel ni les autres familles
-- ne les lisent. La direction désigne les représentants de classe et retire une publication.

CREATE TABLE IF NOT EXISTS public.ent_representant_classe (
    id                UUID PRIMARY KEY,
    etablissement_id  UUID NOT NULL,
    classe_id         UUID NOT NULL,
    personne_id       UUID NOT NULL,
    du                DATE NOT NULL,
    fin_le            DATE,
    designe_par       UUID NOT NULL,
    cree_le           TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_representant_classe_dates_chk CHECK (fin_le IS NULL OR fin_le >= du),
    CONSTRAINT ent_representant_classe_classe_fk FOREIGN KEY (etablissement_id, classe_id)
        REFERENCES public.ent_classe (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_representant_classe_personne_fk FOREIGN KEY (etablissement_id, personne_id)
        REFERENCES public.ent_personne (etablissement_id, id) ON DELETE RESTRICT
);
CREATE UNIQUE INDEX IF NOT EXISTS ent_representant_classe_actif_uq ON public.ent_representant_classe (etablissement_id, classe_id, personne_id) WHERE fin_le IS NULL;

CREATE TABLE IF NOT EXISTS public.ent_representant_fil (
    id                UUID PRIMARY KEY,
    etablissement_id  UUID NOT NULL,
    classe_id         UUID,
    auteur_user_id    UUID NOT NULL,
    sujet             TEXT NOT NULL CHECK (char_length(btrim(sujet)) BETWEEN 1 AND 160 AND sujet !~ '[\r\n]'),
    cree_le           TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_representant_fil_etab_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_representant_fil_classe_fk FOREIGN KEY (etablissement_id, classe_id)
        REFERENCES public.ent_classe (etablissement_id, id) ON DELETE RESTRICT
);

CREATE TABLE IF NOT EXISTS public.ent_representant_message (
    id                UUID PRIMARY KEY,
    etablissement_id  UUID NOT NULL,
    fil_id            UUID NOT NULL,
    auteur_user_id    UUID NOT NULL,
    texte             TEXT NOT NULL CHECK (char_length(btrim(texte)) BETWEEN 1 AND 4000),
    cree_le           TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_representant_message_fil_fk FOREIGN KEY (etablissement_id, fil_id)
        REFERENCES public.ent_representant_fil (etablissement_id, id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS ent_representant_message_fil_idx ON public.ent_representant_message (etablissement_id, fil_id, cree_le);

CREATE TABLE IF NOT EXISTS public.ent_representant_publication (
    id                UUID PRIMARY KEY,
    etablissement_id  UUID NOT NULL,
    classe_id         UUID,
    auteur_user_id    UUID NOT NULL,
    titre             TEXT NOT NULL CHECK (char_length(btrim(titre)) BETWEEN 1 AND 160 AND titre !~ '[\r\n]'),
    texte             TEXT NOT NULL CHECK (char_length(btrim(texte)) BETWEEN 1 AND 8000),
    publie_le         TIMESTAMPTZ NOT NULL DEFAULT now(),
    retire_le         TIMESTAMPTZ,
    retire_par        UUID,
    CONSTRAINT ent_representant_publication_retrait_chk CHECK ((retire_le IS NULL) = (retire_par IS NULL)),
    CONSTRAINT ent_representant_publication_etab_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_representant_publication_classe_fk FOREIGN KEY (etablissement_id, classe_id)
        REFERENCES public.ent_classe (etablissement_id, id) ON DELETE RESTRICT
);

SELECT ent_rls_poser(ARRAY['ent_representant_classe', 'ent_representant_fil', 'ent_representant_message', 'ent_representant_publication']);
