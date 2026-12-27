-- 7621 — Socle 50 (premier degré), suite L35 : alerte de l'appel en retard (réglable par école) et photos de classe
-- partagées aux familles sous le droit à l'image (usage « fil de la classe »). Additive et rejouable.

ALTER TABLE public.ent_ecole_profil
    ADD COLUMN IF NOT EXISTS alerte_appel_retard BOOLEAN NOT NULL DEFAULT true;

CREATE TABLE IF NOT EXISTS public.ent_ecole_photo (
    id                UUID PRIMARY KEY,
    etablissement_id  UUID NOT NULL,
    classe_id         UUID NOT NULL,
    object_key        TEXT NOT NULL,
    mime              TEXT NOT NULL,
    taille_octets     INTEGER NOT NULL CHECK (taille_octets >= 0),
    legende           TEXT NOT NULL DEFAULT '' CHECK (length(legende) <= 200),
    publiee_par       UUID NOT NULL,
    publiee_le        TIMESTAMPTZ NOT NULL DEFAULT now(),
    retiree_par       UUID,
    retiree_le        TIMESTAMPTZ,
    CONSTRAINT ent_ecole_photo_retrait_chk CHECK ((retiree_le IS NULL) = (retiree_par IS NULL)),
    CONSTRAINT ent_ecole_photo_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_ecole_photo_classe_fk FOREIGN KEY (etablissement_id, classe_id)
        REFERENCES public.ent_classe (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_ecole_photo_classe_idx
    ON public.ent_ecole_photo (etablissement_id, classe_id, publiee_le DESC);

-- Les élèves reconnaissables sur la photo : leur autorisation est relue à chaque affichage aux familles.
CREATE TABLE IF NOT EXISTS public.ent_ecole_photo_eleve (
    etablissement_id  UUID NOT NULL,
    photo_id          UUID NOT NULL,
    eleve_id          UUID NOT NULL,
    cree_le           TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (etablissement_id, photo_id, eleve_id),
    CONSTRAINT ent_ecole_photo_eleve_photo_fk FOREIGN KEY (etablissement_id, photo_id)
        REFERENCES public.ent_ecole_photo (etablissement_id, id) ON DELETE CASCADE,
    CONSTRAINT ent_ecole_photo_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id) ON DELETE CASCADE
);

SELECT ent_rls_poser(ARRAY['ent_ecole_photo', 'ent_ecole_photo_eleve']);
