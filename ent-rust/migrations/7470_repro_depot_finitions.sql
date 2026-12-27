-- 7470 — Socle 44, lot RM5 (PB6) : demander des copies de bout en bout.
-- * `ent_dem_repro_fichier` : le PDF déposé pour être imprimé. Son `id` est le `document_id` de
--   `ent_dem_repro_document` : un tirage est éphémère (ni version, ni signature, ni conservation au socle 7), il est
--   donc stocké ici, avec effacement automatique. La clé d'objet commence toujours par l'établissement.
-- * Finitions (perforation, plastification, reliure) et consigne courte, figées après le dépôt comme la couleur.
-- * Réglages par site : couleur soumise à validation, finitions offertes, rappel et conservation.
-- Additive et rejouable. RLS posée. Aucune donnée d'élève.

CREATE TABLE IF NOT EXISTS public.ent_dem_repro_fichier (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    depose_par_personne_id UUID NOT NULL,
    nom_affiche TEXT NOT NULL CHECK (length(btrim(nom_affiche)) BETWEEN 1 AND 120),
    cle_objet TEXT NOT NULL CHECK (length(cle_objet) <= 300),
    taille_octets BIGINT NOT NULL CHECK (taille_octets > 0),
    pages INT NOT NULL CHECK (pages BETWEEN 1 AND 2000),
    depose_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    rattache_le TIMESTAMPTZ,
    efface_le TIMESTAMPTZ,
    CONSTRAINT ent_dem_repro_fichier_cle_chk CHECK (cle_objet LIKE etablissement_id::text || '/%'),
    CONSTRAINT ent_dem_repro_fichier_personne_cfk FOREIGN KEY (etablissement_id, depose_par_personne_id)
        REFERENCES public.ent_personne (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_dem_repro_fichier_orphelin_idx
    ON public.ent_dem_repro_fichier (etablissement_id, depose_le) WHERE rattache_le IS NULL AND efface_le IS NULL;

ALTER TABLE public.ent_dem_repro ADD COLUMN IF NOT EXISTS perforation BOOLEAN NOT NULL DEFAULT false;
ALTER TABLE public.ent_dem_repro ADD COLUMN IF NOT EXISTS plastification BOOLEAN NOT NULL DEFAULT false;
ALTER TABLE public.ent_dem_repro ADD COLUMN IF NOT EXISTS reliure BOOLEAN NOT NULL DEFAULT false;
ALTER TABLE public.ent_dem_repro ADD COLUMN IF NOT EXISTS consigne TEXT
    CHECK (consigne IS NULL OR length(consigne) <= 200);

ALTER TABLE public.ent_dem_repro_site_reglage ADD COLUMN IF NOT EXISTS couleur_a_valider BOOLEAN NOT NULL DEFAULT true;
ALTER TABLE public.ent_dem_repro_site_reglage ADD COLUMN IF NOT EXISTS perforation BOOLEAN NOT NULL DEFAULT true;
ALTER TABLE public.ent_dem_repro_site_reglage ADD COLUMN IF NOT EXISTS plastification BOOLEAN NOT NULL DEFAULT true;
ALTER TABLE public.ent_dem_repro_site_reglage ADD COLUMN IF NOT EXISTS reliure BOOLEAN NOT NULL DEFAULT true;
ALTER TABLE public.ent_dem_repro_site_reglage ADD COLUMN IF NOT EXISTS a3 BOOLEAN NOT NULL DEFAULT true;
ALTER TABLE public.ent_dem_repro_site_reglage ADD COLUMN IF NOT EXISTS rappel_retrait_jours SMALLINT NOT NULL DEFAULT 3
    CHECK (rappel_retrait_jours BETWEEN 0 AND 15);
ALTER TABLE public.ent_dem_repro_site_reglage ADD COLUMN IF NOT EXISTS conservation_jours SMALLINT NOT NULL DEFAULT 30
    CHECK (conservation_jours BETWEEN 1 AND 60);

CREATE OR REPLACE FUNCTION ent_dem_repro_garde() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'ent_dem_repro : suppression interdite (NJ-89)' USING ERRCODE = '23001';
    END IF;
    IF NEW.etablissement_id <> OLD.etablissement_id OR NEW.demande_id <> OLD.demande_id
       OR NEW.couleur <> OLD.couleur OR NEW.copies_total <> OLD.copies_total OR NEW.cree_le <> OLD.cree_le
       OR NEW.validation_requise <> OLD.validation_requise
       OR NEW.perforation <> OLD.perforation OR NEW.plastification <> OLD.plastification
       OR NEW.reliure <> OLD.reliure OR NEW.consigne IS DISTINCT FROM OLD.consigne THEN
        RAISE EXCEPTION 'ent_dem_repro : options et quantité de la demande figées après dépôt (DRM-07)'
            USING ERRCODE = '23001';
    END IF;
    RETURN NEW;
END
$$;

SELECT ent_rls_poser(ARRAY['ent_dem_repro_fichier']);
