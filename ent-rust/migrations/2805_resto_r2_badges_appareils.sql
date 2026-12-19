-- 2805 — Socle 40, lot R2 (self), première tranche : badges de restauration et appareils du self.
--
-- * un badge est un identifiant ALÉATOIRE propre à la restauration (ni INE ni numéro d'élève), stocké sous forme
--   d'EMPREINTE ; on n'affiche que ses 4 derniers caractères (R-RS13) ;
-- * un seul badge ACTIF par élève ; perte ou remplacement : l'ancien est clos avec une cause codée, jamais supprimé ;
-- * un appareil est une tablette ou un lecteur du self, rattaché à un point de service.
-- Additive. Règle 38 : en fin de tableau MIGRATIONS ; fonctions avec `search_path`.

CREATE TABLE IF NOT EXISTS public.ent_repas_badge (
    id                UUID PRIMARY KEY,
    etablissement_id  UUID NOT NULL,
    eleve_id          UUID NOT NULL,
    empreinte         TEXT NOT NULL,
    fin_affichee      TEXT NOT NULL,
    actif_du          TIMESTAMPTZ NOT NULL DEFAULT now(),
    actif_au          TIMESTAMPTZ,
    cause_fin         TEXT,
    emis_par          UUID,
    cree_le           TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_repas_badge_empreinte_chk CHECK (empreinte ~ '^h1:[0-9a-f]{64}$'),
    CONSTRAINT ent_repas_badge_fin_chk CHECK (char_length(fin_affichee) = 4),
    CONSTRAINT ent_repas_badge_cause_chk CHECK (cause_fin IS NULL OR cause_fin IN ('perdu', 'remplace', 'depart', 'autre')),
    CONSTRAINT ent_repas_badge_clos_chk CHECK ((actif_au IS NULL) = (cause_fin IS NULL)),
    CONSTRAINT ent_repas_badge_etab_id_uniq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_repas_badge_empreinte_uniq UNIQUE (etablissement_id, empreinte),
    CONSTRAINT ent_repas_badge_eleve_fkey
        FOREIGN KEY (etablissement_id, eleve_id) REFERENCES public.ent_eleve (etablissement_id, id)
);

-- Un seul badge actif par élève.
CREATE UNIQUE INDEX IF NOT EXISTS ent_repas_badge_actif_uq
    ON public.ent_repas_badge (etablissement_id, eleve_id) WHERE actif_au IS NULL;

-- Un badge ne se supprime pas et ne change pas ; seule sa clôture (une fois) est possible.
CREATE OR REPLACE FUNCTION public.ent_trg_repas_badge_fait() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'badge de restauration : une ligne ne se supprime pas (clore avec une cause)'
            USING ERRCODE = 'check_violation';
    END IF;
    -- Fusion de deux fiches d'élève : seul le repointage de `eleve_id` est permis (drapeau posé par la fusion).
    IF public.ent_fusion_en_cours() AND (to_jsonb(NEW) - 'eleve_id') = (to_jsonb(OLD) - 'eleve_id') THEN
        RETURN NEW;
    END IF;
    IF (NEW.id, NEW.etablissement_id, NEW.eleve_id, NEW.empreinte, NEW.fin_affichee, NEW.actif_du, NEW.emis_par, NEW.cree_le)
       IS DISTINCT FROM
       (OLD.id, OLD.etablissement_id, OLD.eleve_id, OLD.empreinte, OLD.fin_affichee, OLD.actif_du, OLD.emis_par, OLD.cree_le) THEN
        RAISE EXCEPTION 'badge de restauration : seule la clôture est possible' USING ERRCODE = 'check_violation';
    END IF;
    IF OLD.actif_au IS NOT NULL AND (NEW.actif_au IS DISTINCT FROM OLD.actif_au OR NEW.cause_fin IS DISTINCT FROM OLD.cause_fin) THEN
        RAISE EXCEPTION 'badge de restauration : une clôture ne se défait pas' USING ERRCODE = 'check_violation';
    END IF;
    RETURN NEW;
END
$$;

DROP TRIGGER IF EXISTS ent_repas_badge_fait ON public.ent_repas_badge;
CREATE TRIGGER ent_repas_badge_fait
    BEFORE UPDATE OR DELETE ON public.ent_repas_badge
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_repas_badge_fait();

CREATE TABLE IF NOT EXISTS public.ent_repas_appareil (
    id                UUID PRIMARY KEY,
    etablissement_id  UUID NOT NULL,
    point_id          UUID,
    libelle           TEXT NOT NULL,
    enregistre_par    UUID,
    actif             BOOLEAN NOT NULL DEFAULT true,
    cree_le           TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le        TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_repas_appareil_libelle_chk CHECK (char_length(btrim(libelle)) BETWEEN 1 AND 120),
    CONSTRAINT ent_repas_appareil_etab_id_uniq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_repas_appareil_point_fkey
        FOREIGN KEY (etablissement_id, point_id) REFERENCES public.ent_repas_point_service (etablissement_id, id)
);

CREATE INDEX IF NOT EXISTS ent_repas_appareil_etab_idx ON public.ent_repas_appareil (etablissement_id, actif);

SELECT ent_rls_poser(ARRAY['ent_repas_badge', 'ent_repas_appareil']);
