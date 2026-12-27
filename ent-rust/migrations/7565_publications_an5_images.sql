-- Socle 17, lot AN5 : images jointes aux publications, élèves reconnaissables déclarés par l'auteur, signalements.
-- L'accord d'image n'est **jamais** copié ici : il est demandé au socle 18 à chaque affichage (R-PB4, R-PB26).
-- Aucun BYTEA (fichiers par `ent_objet`), aucun JSON (D-036).

CREATE TABLE IF NOT EXISTS public.ent_pub_image (
    id                   UUID PRIMARY KEY,
    etablissement_id     UUID NOT NULL,
    publication_id       UUID NOT NULL,
    cle_objet            TEXT NOT NULL,
    mime                 TEXT NOT NULL CHECK (mime IN ('image/jpeg', 'image/png', 'image/webp')),
    texte_alternatif     TEXT NOT NULL CHECK (char_length(btrim(texte_alternatif)) BETWEEN 3 AND 300),
    personnes_reconnaissables TEXT NOT NULL CHECK (personnes_reconnaissables IN ('aucune', 'listees')),
    atteste_par_user_id  UUID NOT NULL REFERENCES public.ent_user (id) ON DELETE RESTRICT,
    atteste_le           TIMESTAMPTZ NOT NULL DEFAULT now(),
    masquee_le           TIMESTAMPTZ,
    masquage_code        TEXT CHECK (masquage_code IN ('signalement', 'direction')),
    supprimee_le         TIMESTAMPTZ,
    cree_le              TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le           TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_pub_image_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_pub_image_masquage_chk CHECK ((masquee_le IS NULL) = (masquage_code IS NULL)),
    CONSTRAINT ent_pub_image_publication_fk FOREIGN KEY (etablissement_id, publication_id)
        REFERENCES public.ent_pub_publication (etablissement_id, id)
);
CREATE INDEX IF NOT EXISTS ent_pub_image_publication_idx
    ON public.ent_pub_image (etablissement_id, publication_id) WHERE supprimee_le IS NULL;

CREATE TABLE IF NOT EXISTS public.ent_pub_image_eleve (
    id               UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL,
    image_id         UUID NOT NULL,
    eleve_id         UUID NOT NULL,
    cree_le          TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le       TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_pub_image_eleve_image_fk FOREIGN KEY (etablissement_id, image_id)
        REFERENCES public.ent_pub_image (etablissement_id, id),
    CONSTRAINT ent_pub_image_eleve_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id)
);
CREATE INDEX IF NOT EXISTS ent_pub_image_eleve_image_idx ON public.ent_pub_image_eleve (etablissement_id, image_id);
CREATE INDEX IF NOT EXISTS ent_pub_image_eleve_eleve_idx ON public.ent_pub_image_eleve (etablissement_id, eleve_id);

CREATE TABLE IF NOT EXISTS public.ent_pub_signalement (
    id               UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL,
    publication_id   UUID NOT NULL,
    image_id         UUID NOT NULL,
    par_user_id      UUID NOT NULL REFERENCES public.ent_user (id) ON DELETE RESTRICT,
    motif_code       TEXT NOT NULL CHECK (motif_code IN ('je_suis_dessus', 'mon_enfant_y_est', 'erreur', 'autre')),
    commentaire      TEXT CHECK (commentaire IS NULL OR char_length(commentaire) <= 500),
    masque_image     BOOLEAN NOT NULL,
    traite_le        TIMESTAMPTZ,
    traite_par_user_id UUID REFERENCES public.ent_user (id) ON DELETE RESTRICT,
    decision         TEXT CHECK (decision IN ('maintenue', 'retiree')),
    cree_le          TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le       TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_pub_signalement_traite_chk CHECK ((traite_le IS NULL) = (decision IS NULL)),
    CONSTRAINT ent_pub_signalement_image_fk FOREIGN KEY (etablissement_id, image_id)
        REFERENCES public.ent_pub_image (etablissement_id, id)
);
CREATE INDEX IF NOT EXISTS ent_pub_signalement_ouvert_idx
    ON public.ent_pub_signalement (etablissement_id, cree_le) WHERE traite_le IS NULL;

SELECT ent_rls_poser(ARRAY['ent_pub_image', 'ent_pub_image_eleve', 'ent_pub_signalement']);
