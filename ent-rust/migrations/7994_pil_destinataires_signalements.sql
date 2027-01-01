-- Socle 47, PI5 : liste fermée des destinataires externes avec leur base légale (IND-276), et signalement d'un chiffre qui
-- permettrait de reconnaître quelqu'un (IND-296, 297). Un export peut nommer son destinataire.
CREATE TABLE IF NOT EXISTS public.pil_destinataire (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    libelle TEXT NOT NULL CHECK (char_length(btrim(libelle)) BETWEEN 1 AND 160),
    base_legale TEXT NOT NULL CHECK (char_length(btrim(base_legale)) BETWEEN 1 AND 300),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    retire_le TIMESTAMPTZ,
    CONSTRAINT pil_destinataire_etab_id_uq UNIQUE (etablissement_id, id)
);

CREATE TABLE IF NOT EXISTS public.pil_signalement (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    indicateur_code TEXT NOT NULL CHECK (char_length(indicateur_code) BETWEEN 1 AND 80),
    motif TEXT NOT NULL CHECK (char_length(btrim(motif)) BETWEEN 1 AND 500),
    signale_par UUID NOT NULL,
    signale_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    reponse TEXT CHECK (reponse IS NULL OR char_length(btrim(reponse)) BETWEEN 1 AND 500),
    traite_par UUID,
    traite_le TIMESTAMPTZ,
    CONSTRAINT pil_signalement_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT pil_signalement_traitement_chk CHECK ((reponse IS NULL) = (traite_le IS NULL))
);
SELECT ent_rls_poser(ARRAY['pil_destinataire', 'pil_signalement']);

ALTER TABLE public.pil_export ADD COLUMN IF NOT EXISTS destinataire_id UUID;
ALTER TABLE public.pil_export DROP CONSTRAINT IF EXISTS pil_export_destinataire_fk;
ALTER TABLE public.pil_export ADD CONSTRAINT pil_export_destinataire_fk FOREIGN KEY (etablissement_id, destinataire_id)
    REFERENCES public.pil_destinataire (etablissement_id, id);
