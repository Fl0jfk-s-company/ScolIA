-- 2803 — Socle 40, lot R1 : services (horaires, jours d'ouverture), points de service, formules.
--
-- * un service (`ent_repas_activite`) gagne ses horaires et ses jours d'ouverture (R-RS4 : aucun seuil codé) ;
-- * un point de service est un lieu où l'on sert (self, réfectoire) ;
-- * une formule dit ce qui rend un repas dû à ce service (forfait / réservation / ticket) et qui y accède.
-- Additive. Règle 38 : en fin de tableau MIGRATIONS ; RLS par `ent_rls_poser`.

ALTER TABLE public.ent_repas_activite ADD COLUMN IF NOT EXISTS heure_debut TIME;
ALTER TABLE public.ent_repas_activite ADD COLUMN IF NOT EXISTS heure_fin TIME;
ALTER TABLE public.ent_repas_activite ADD COLUMN IF NOT EXISTS ouvert_lun BOOLEAN NOT NULL DEFAULT true;
ALTER TABLE public.ent_repas_activite ADD COLUMN IF NOT EXISTS ouvert_mar BOOLEAN NOT NULL DEFAULT true;
ALTER TABLE public.ent_repas_activite ADD COLUMN IF NOT EXISTS ouvert_mer BOOLEAN NOT NULL DEFAULT true;
ALTER TABLE public.ent_repas_activite ADD COLUMN IF NOT EXISTS ouvert_jeu BOOLEAN NOT NULL DEFAULT true;
ALTER TABLE public.ent_repas_activite ADD COLUMN IF NOT EXISTS ouvert_ven BOOLEAN NOT NULL DEFAULT true;
ALTER TABLE public.ent_repas_activite ADD COLUMN IF NOT EXISTS ouvert_sam BOOLEAN NOT NULL DEFAULT false;
ALTER TABLE public.ent_repas_activite ADD COLUMN IF NOT EXISTS ouvert_dim BOOLEAN NOT NULL DEFAULT false;
ALTER TABLE public.ent_repas_activite ADD COLUMN IF NOT EXISTS modifie_le TIMESTAMPTZ NOT NULL DEFAULT now();

DO $$
BEGIN
    IF NOT EXISTS (SELECT 1 FROM pg_catalog.pg_constraint WHERE conname = 'ent_repas_activite_horaires_chk') THEN
        ALTER TABLE public.ent_repas_activite
            ADD CONSTRAINT ent_repas_activite_horaires_chk CHECK (
                (heure_debut IS NULL) = (heure_fin IS NULL)
                AND (heure_debut IS NULL OR heure_fin > heure_debut));
    END IF;
END $$;

CREATE TABLE IF NOT EXISTS public.ent_repas_point_service (
    id                UUID PRIMARY KEY,
    etablissement_id  UUID NOT NULL,
    libelle           TEXT NOT NULL,
    actif             BOOLEAN NOT NULL DEFAULT true,
    cree_le           TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le        TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_repas_point_service_libelle_chk CHECK (char_length(btrim(libelle)) BETWEEN 1 AND 120),
    CONSTRAINT ent_repas_point_service_etab_id_uniq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_repas_point_service_libelle_uniq UNIQUE (etablissement_id, libelle)
);

-- Une formule par service (la formule « forfait » du déjeuner, la formule « ticket » du déjeuner, etc.). Pour
-- un même service et un même code, une seule ligne.
CREATE TABLE IF NOT EXISTS public.ent_repas_formule (
    id                          UUID PRIMARY KEY,
    etablissement_id            UUID NOT NULL,
    activite_id                 UUID NOT NULL,
    code                        TEXT NOT NULL,
    ouverte_dp                  BOOLEAN NOT NULL DEFAULT true,
    ouverte_internes            BOOLEAN NOT NULL DEFAULT true,
    ouverte_externes            BOOLEAN NOT NULL DEFAULT false,
    ouverte_commensaux          BOOLEAN NOT NULL DEFAULT false,
    heure_limite_reservation    TIME,
    veille                      BOOLEAN NOT NULL DEFAULT false,
    heure_limite_annulation     TIME,
    annulation_forfait_permise  BOOLEAN NOT NULL DEFAULT false,
    cree_le                     TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le                  TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_repas_formule_code_chk CHECK (code IN ('forfait', 'reservation', 'ticket')),
    CONSTRAINT ent_repas_formule_etab_id_uniq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_repas_formule_service_code_uniq UNIQUE (etablissement_id, activite_id, code),
    CONSTRAINT ent_repas_formule_activite_fkey
        FOREIGN KEY (etablissement_id, activite_id) REFERENCES public.ent_repas_activite (etablissement_id, id)
);

CREATE INDEX IF NOT EXISTS ent_repas_formule_activite_idx
    ON public.ent_repas_formule (etablissement_id, activite_id);

SELECT ent_rls_poser(ARRAY['ent_repas_point_service', 'ent_repas_formule']);
