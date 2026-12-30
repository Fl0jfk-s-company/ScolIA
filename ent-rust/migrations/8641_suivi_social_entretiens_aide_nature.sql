-- 8641 — Socle 36 : service social (SOC-190, SOC-191) et aide d'urgence en nature (SOC-317, R-SOC37).
--
-- * `ent_sui_social_entretien` : date, durée, avec qui. Aucune note (le cabinet viendra avec l'hébergement de santé). Ajout seul.
-- * `ent_sui_accompagnement` : un suivi social ouvert, clos une fois ; les démarches sont des codes datés, en ajout seul.
-- * `ent_fs_aide_nature` : des repas, des titres de transport ou des fournitures accordés sans facture ; les remises sont
--   notées au fil de l'eau (ajout seul). Aucun motif.
-- Additive et rejouable.

CREATE TABLE IF NOT EXISTS public.ent_sui_social_entretien (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    eleve_id UUID NOT NULL,
    le DATE NOT NULL,
    duree_minutes INTEGER NOT NULL CHECK (duree_minutes BETWEEN 5 AND 480),
    nature_code TEXT NOT NULL CHECK (nature_code IN ('eleve', 'famille', 'partenaire')),
    par_user_id UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_sui_social_entretien_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_sui_social_entretien_eleve_idx ON public.ent_sui_social_entretien (etablissement_id, eleve_id, le);

CREATE TABLE IF NOT EXISTS public.ent_sui_accompagnement (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    eleve_id UUID NOT NULL,
    ouvert_le DATE NOT NULL,
    ouvert_par_user_id UUID NOT NULL,
    clos_le DATE,
    motif_cloture_code TEXT CHECK (motif_cloture_code IS NULL OR motif_cloture_code IN ('abouti', 'depart', 'refus', 'autre')),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_sui_accompagnement_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_sui_accompagnement_cloture_chk CHECK ((clos_le IS NULL) = (motif_cloture_code IS NULL)),
    CONSTRAINT ent_sui_accompagnement_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id) ON DELETE RESTRICT
);
CREATE UNIQUE INDEX IF NOT EXISTS ent_sui_accompagnement_ouvert_uq
    ON public.ent_sui_accompagnement (etablissement_id, eleve_id) WHERE clos_le IS NULL;

CREATE TABLE IF NOT EXISTS public.ent_sui_accompagnement_demarche (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    accompagnement_id UUID NOT NULL,
    code TEXT NOT NULL CHECK (code IN ('bourse', 'cantine', 'transport', 'sante', 'logement', 'aide_financiere', 'handicap', 'autre')),
    le DATE NOT NULL,
    par_user_id UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_sui_accompagnement_demarche_fk FOREIGN KEY (etablissement_id, accompagnement_id)
        REFERENCES public.ent_sui_accompagnement (etablissement_id, id) ON DELETE RESTRICT
);

CREATE TABLE IF NOT EXISTS public.ent_fs_aide_nature (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    eleve_id UUID NOT NULL,
    nature_code TEXT NOT NULL CHECK (nature_code IN ('repas', 'transport', 'fournitures', 'autre')),
    quantite INTEGER NOT NULL CHECK (quantite BETWEEN 1 AND 200),
    du DATE NOT NULL,
    au DATE NOT NULL,
    accordee_par_user_id UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_fs_aide_nature_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_fs_aide_nature_periode_chk CHECK (au >= du),
    CONSTRAINT ent_fs_aide_nature_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id) ON DELETE RESTRICT
);

CREATE TABLE IF NOT EXISTS public.ent_fs_aide_nature_remise (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    aide_id UUID NOT NULL,
    quantite INTEGER NOT NULL CHECK (quantite BETWEEN 1 AND 200),
    le DATE NOT NULL,
    par_user_id UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_fs_aide_nature_remise_fk FOREIGN KEY (etablissement_id, aide_id)
        REFERENCES public.ent_fs_aide_nature (etablissement_id, id) ON DELETE RESTRICT
);

CREATE OR REPLACE FUNCTION public.ent_trg_sui_accompagnement() RETURNS trigger AS $$
BEGIN
    -- Destruction à l'échéance (socle 36, SO11) : même exception que les autres tables du suivi (2729).
    IF TG_OP = 'DELETE' AND COALESCE(current_setting('ent.sui_destruction', true), '') = 'on' THEN
        RETURN OLD;
    END IF;
    IF TG_OP = 'DELETE' OR OLD.clos_le IS NOT NULL
       OR (to_jsonb(NEW) - 'clos_le' - 'motif_cloture_code') IS DISTINCT FROM (to_jsonb(OLD) - 'clos_le' - 'motif_cloture_code') THEN
        RAISE EXCEPTION 'ent_sui_accompagnement : seule la clôture se pose, une fois';
    END IF;
    RETURN NEW;
END
$$ LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp;
DROP TRIGGER IF EXISTS ent_sui_accompagnement_cloture ON public.ent_sui_accompagnement;
CREATE TRIGGER ent_sui_accompagnement_cloture BEFORE UPDATE OR DELETE ON public.ent_sui_accompagnement
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_sui_accompagnement();

DO $$
DECLARE
    t TEXT;
BEGIN
    FOREACH t IN ARRAY ARRAY['ent_sui_social_entretien', 'ent_sui_accompagnement_demarche', 'ent_fs_aide_nature', 'ent_fs_aide_nature_remise'] LOOP
        EXECUTE format('DROP TRIGGER IF EXISTS %I ON public.%I', t || '_ajout_seul', t);
        EXECUTE format('CREATE TRIGGER %I BEFORE UPDATE OR DELETE ON public.%I FOR EACH ROW EXECUTE FUNCTION public.ent_trg_ip_ajout_seul()',
                       t || '_ajout_seul', t);
        EXECUTE format('DROP TRIGGER IF EXISTS %I ON public.%I', t || '_truncate', t);
        EXECUTE format('CREATE TRIGGER %I BEFORE TRUNCATE ON public.%I FOR EACH STATEMENT EXECUTE FUNCTION public.ent_trg_ip_ajout_seul()',
                       t || '_truncate', t);
    END LOOP;
END
$$;

SELECT ent_rls_poser(ARRAY['ent_sui_social_entretien', 'ent_sui_accompagnement', 'ent_sui_accompagnement_demarche',
                           'ent_fs_aide_nature', 'ent_fs_aide_nature_remise']);
