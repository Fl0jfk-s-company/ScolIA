-- Socle 46, lot DEM5 (suite) : dossier de séance, secrétaire, arrivées et départs, amendement, diffusion du projet de PV.

ALTER TABLE public.ent_seance ADD COLUMN IF NOT EXISTS secretaire_mandat_id UUID;
ALTER TABLE public.ent_seance ADD COLUMN IF NOT EXISTS pv_diffuse_le TIMESTAMPTZ;
ALTER TABLE public.ent_seance_presence ADD COLUMN IF NOT EXISTS arrive_a TIMESTAMPTZ;
ALTER TABLE public.ent_seance_presence ADD COLUMN IF NOT EXISTS parti_a TIMESTAMPTZ;
ALTER TABLE public.ent_seance_point ADD COLUMN IF NOT EXISTS texte_amende TEXT CHECK (texte_amende IS NULL OR char_length(texte_amende) <= 20000);

-- Pièces du dossier de séance (IVD-181, 303, 304) : une pièce annoncée sans fichier bloque la convocation (R-IVD42) ;
-- une pièce nominative n'est jamais remise à un membre élève (R-IVD41).
CREATE TABLE IF NOT EXISTS public.ent_seance_piece (
    id               UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    seance_id        UUID NOT NULL,
    intitule         TEXT NOT NULL CHECK (char_length(btrim(intitule)) BETWEEN 1 AND 200),
    nominative       BOOLEAN NOT NULL DEFAULT false,
    storage_key      TEXT,
    mime             TEXT,
    taille           BIGINT,
    sha256           TEXT,
    ajoutee_par      UUID NOT NULL,
    ajoutee_le       TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_seance_piece_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_seance_piece_fichier_chk CHECK ((storage_key IS NULL) = (mime IS NULL) AND (storage_key IS NULL) = (taille IS NULL) AND (storage_key IS NULL) = (sha256 IS NULL)),
    CONSTRAINT ent_seance_piece_seance_fk FOREIGN KEY (etablissement_id, seance_id)
        REFERENCES public.ent_seance (etablissement_id, id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS ent_seance_piece_seance_idx ON public.ent_seance_piece (etablissement_id, seance_id);

SELECT ent_rls_poser(ARRAY['ent_seance_piece']);
