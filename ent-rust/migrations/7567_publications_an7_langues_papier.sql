-- Socle 17, lot AN7 : traductions et versions simples **relues par un humain**, trace des lots de courriers papier.
-- Aucun fournisseur externe. Aucun JSON (D-036). Une traduction ne vaut que pour la version qu'elle traduit.

CREATE TABLE IF NOT EXISTS public.ent_pub_traduction (
    id                 UUID PRIMARY KEY,
    etablissement_id   UUID NOT NULL,
    publication_id     UUID NOT NULL,
    version_numero     INTEGER NOT NULL,
    langue             TEXT NOT NULL CHECK (langue ~ '^[a-z]{2,3}$'),
    falc               BOOLEAN NOT NULL DEFAULT false,
    titre              TEXT NOT NULL CHECK (char_length(btrim(titre)) BETWEEN 1 AND 120),
    chapeau            TEXT CHECK (chapeau IS NULL OR char_length(chapeau) <= 300),
    corps              TEXT NOT NULL CHECK (char_length(btrim(corps)) BETWEEN 1 AND 8000),
    saisie_par_user_id UUID NOT NULL REFERENCES public.ent_user (id) ON DELETE RESTRICT,
    relue_par_user_id  UUID REFERENCES public.ent_user (id) ON DELETE RESTRICT,
    relue_le           TIMESTAMPTZ,
    cree_le            TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le         TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_pub_traduction_uq UNIQUE (etablissement_id, publication_id, version_numero, langue, falc),
    CONSTRAINT ent_pub_traduction_falc_chk CHECK (falc OR langue <> 'fr'),
    CONSTRAINT ent_pub_traduction_relue_chk CHECK ((relue_le IS NULL) = (relue_par_user_id IS NULL)),
    CONSTRAINT ent_pub_traduction_publication_fk FOREIGN KEY (etablissement_id, publication_id)
        REFERENCES public.ent_pub_publication (etablissement_id, id)
);

CREATE TABLE IF NOT EXISTS public.ent_pub_lot_papier (
    id               UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL,
    publication_id   UUID NOT NULL,
    genere_par_user_id UUID NOT NULL REFERENCES public.ent_user (id) ON DELETE RESTRICT,
    nb_lettres       INTEGER NOT NULL CHECK (nb_lettres >= 0),
    nb_adresses_non_imprimees INTEGER NOT NULL CHECK (nb_adresses_non_imprimees >= 0),
    cree_le          TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le       TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_pub_lot_papier_publication_fk FOREIGN KEY (etablissement_id, publication_id)
        REFERENCES public.ent_pub_publication (etablissement_id, id)
);

SELECT ent_rls_poser(ARRAY['ent_pub_traduction', 'ent_pub_lot_papier']);
