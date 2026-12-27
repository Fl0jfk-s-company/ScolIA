-- 7231 — Socle 40, lot R2 (self) : réglages de la restauration, re-passages, attestation des consignes.
--
-- * un second passage au même service n'est pas un passage (R-RS10) : il est noté à part, en ajout seul ;
-- * attestation hebdomadaire des consignes alimentaires (R-RS33) : module santé actif, ou liste papier signée ;
-- * un seul jeu de réglages par établissement (S-4007 et suivants).

CREATE TABLE IF NOT EXISTS public.ent_repas_reglage (
    etablissement_id              UUID PRIMARY KEY,
    servir_hors_droit             BOOLEAN NOT NULL DEFAULT true,
    part_option_pct               SMALLINT NOT NULL DEFAULT 20,
    semaines_coefficient          SMALLINT NOT NULL DEFAULT 6,
    temoin_jours                  SMALLINT NOT NULL DEFAULT 5,
    froid_max_dixiemes            INTEGER NOT NULL DEFAULT 30,
    chaud_min_dixiemes            INTEGER NOT NULL DEFAULT 630,
    cree_le                       TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le                    TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_par                   UUID,
    CONSTRAINT ent_repas_reglage_chk CHECK (
        part_option_pct BETWEEN 0 AND 100 AND semaines_coefficient BETWEEN 1 AND 26 AND temoin_jours BETWEEN 3 AND 30
        AND froid_max_dixiemes BETWEEN -50 AND 100 AND chaud_min_dixiemes BETWEEN 500 AND 1000)
);

CREATE TABLE IF NOT EXISTS public.ent_repas_repassage (
    id                UUID PRIMARY KEY,
    etablissement_id  UUID NOT NULL,
    eleve_id          UUID NOT NULL,
    activite_id       UUID NOT NULL,
    jour              DATE NOT NULL,
    vu_par            UUID,
    cree_le           TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_repas_repassage_etab_id_uniq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_repas_repassage_eleve_fkey
        FOREIGN KEY (etablissement_id, eleve_id) REFERENCES public.ent_eleve (etablissement_id, id),
    CONSTRAINT ent_repas_repassage_activite_fkey
        FOREIGN KEY (etablissement_id, activite_id) REFERENCES public.ent_repas_activite (etablissement_id, id)
);
CREATE INDEX IF NOT EXISTS ent_repas_repassage_jour_idx ON public.ent_repas_repassage (etablissement_id, jour);

CREATE OR REPLACE FUNCTION public.ent_trg_repas_repassage_fait() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP = 'UPDATE' AND public.ent_fusion_en_cours() AND (to_jsonb(NEW) - 'eleve_id') = (to_jsonb(OLD) - 'eleve_id') THEN
        RETURN NEW;
    END IF;
    RAISE EXCEPTION 're-passage : journal en ajout seul' USING ERRCODE = 'check_violation';
END
$$;
DROP TRIGGER IF EXISTS ent_repas_repassage_fait ON public.ent_repas_repassage;
CREATE TRIGGER ent_repas_repassage_fait
    BEFORE UPDATE OR DELETE ON public.ent_repas_repassage
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_repas_repassage_fait();

CREATE TABLE IF NOT EXISTS public.ent_repas_attestation_consignes (
    id                UUID PRIMARY KEY,
    etablissement_id  UUID NOT NULL,
    semaine_du        DATE NOT NULL,
    mode              TEXT NOT NULL,
    atteste_par       UUID,
    cree_le           TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_repas_attestation_mode_chk CHECK (mode IN ('n1_actif', 'liste_papier')),
    CONSTRAINT ent_repas_attestation_lundi_chk CHECK (EXTRACT(ISODOW FROM semaine_du) = 1),
    CONSTRAINT ent_repas_attestation_etab_id_uniq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_repas_attestation_semaine_uniq UNIQUE (etablissement_id, semaine_du)
);

SELECT ent_rls_poser(ARRAY['ent_repas_reglage', 'ent_repas_repassage', 'ent_repas_attestation_consignes']);
