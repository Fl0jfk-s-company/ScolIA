-- 3000 — Socle 50 (premier degré), lot E50-0 : profil d'école et niveaux d'une classe.
-- Réf. : docs/socles/50_PREMIER_DEGRE.md §4. Additive et rejouable. Règle 38 : en fin de tableau MIGRATIONS ;
-- fonctions avec `SET search_path`, relations qualifiées `public.`, RLS par `ent_rls_poser`, aucun JSON (D-036).

-- Cibles des clés composites (idempotentes : certaines existent déjà).
CREATE UNIQUE INDEX IF NOT EXISTS ent_site_etab_id_uq ON public.ent_site (etablissement_id, id);
CREATE UNIQUE INDEX IF NOT EXISTS ent_niveau_etab_id_uq ON public.ent_niveau (etablissement_id, id);
SELECT ent_d036_contrainte('public.ent_classe', 'ent_classe_etab_id_uq', 'UNIQUE (etablissement_id, id)');

-- Une ligne par site « école ». Les jours de classe et le seuil sont des réglages, jamais des constantes.
CREATE TABLE IF NOT EXISTS public.ent_ecole_profil (
    id                   UUID PRIMARY KEY,
    etablissement_id     UUID NOT NULL,
    site_id              UUID NOT NULL,
    type_ecole           TEXT NOT NULL,
    uai_ecole            TEXT,
    directeur_user_id    UUID,
    ouvert_lun           BOOLEAN NOT NULL DEFAULT true,
    ouvert_mar           BOOLEAN NOT NULL DEFAULT true,
    ouvert_mer           BOOLEAN NOT NULL DEFAULT false,
    ouvert_jeu           BOOLEAN NOT NULL DEFAULT true,
    ouvert_ven           BOOLEAN NOT NULL DEFAULT true,
    ouvert_sam           BOOLEAN NOT NULL DEFAULT false,
    ouvert_dim           BOOLEAN NOT NULL DEFAULT false,
    seuil_signalement    SMALLINT NOT NULL DEFAULT 4,
    mois_signalement     TEXT NOT NULL DEFAULT 'civil',
    cree_le              TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le           TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_ecole_profil_type_chk CHECK (type_ecole IN ('maternelle', 'elementaire', 'primaire')),
    CONSTRAINT ent_ecole_profil_uai_chk CHECK (uai_ecole IS NULL OR uai_ecole ~ '^[0-9]{7}[A-Z]$'),
    CONSTRAINT ent_ecole_profil_seuil_chk CHECK (seuil_signalement BETWEEN 1 AND 31),
    CONSTRAINT ent_ecole_profil_mois_chk CHECK (mois_signalement IN ('civil', 'glissant')),
    CONSTRAINT ent_ecole_profil_jours_chk CHECK (
        ouvert_lun OR ouvert_mar OR ouvert_mer OR ouvert_jeu OR ouvert_ven OR ouvert_sam OR ouvert_dim),
    CONSTRAINT ent_ecole_profil_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_ecole_profil_site_uq UNIQUE (etablissement_id, site_id),
    CONSTRAINT ent_ecole_profil_site_fk FOREIGN KEY (etablissement_id, site_id)
        REFERENCES public.ent_site (etablissement_id, id) ON DELETE RESTRICT
);

-- Niveaux d'une classe (0..n, trois au plus : classe à plusieurs niveaux).
CREATE TABLE IF NOT EXISTS public.ent_ecole_classe_niveau (
    etablissement_id  UUID NOT NULL,
    classe_id         UUID NOT NULL,
    niveau_id         UUID NOT NULL,
    cree_le           TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (etablissement_id, classe_id, niveau_id),
    CONSTRAINT ent_ecole_classe_niveau_classe_fk FOREIGN KEY (etablissement_id, classe_id)
        REFERENCES public.ent_classe (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_ecole_classe_niveau_niveau_fk FOREIGN KEY (etablissement_id, niveau_id)
        REFERENCES public.ent_niveau (etablissement_id, id) ON DELETE RESTRICT
);

-- Trois niveaux au plus par classe, et la classe doit appartenir à un site qui a un profil d'école.
CREATE OR REPLACE FUNCTION public.ent_trg_ecole_classe_niveau() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
DECLARE
    v_site UUID;
BEGIN
    IF (SELECT count(*) FROM public.ent_ecole_classe_niveau
         WHERE etablissement_id = NEW.etablissement_id AND classe_id = NEW.classe_id) >= 3 THEN
        RAISE EXCEPTION 'classe : trois niveaux au plus' USING ERRCODE = 'check_violation';
    END IF;
    SELECT site_id INTO v_site FROM public.ent_classe
     WHERE etablissement_id = NEW.etablissement_id AND id = NEW.classe_id;
    IF v_site IS NULL OR NOT EXISTS (SELECT 1 FROM public.ent_ecole_profil p
                                      WHERE p.etablissement_id = NEW.etablissement_id AND p.site_id = v_site) THEN
        RAISE EXCEPTION 'classe : le site de la classe n''est pas une école' USING ERRCODE = 'check_violation';
    END IF;
    RETURN NEW;
END
$$;

DROP TRIGGER IF EXISTS ent_ecole_classe_niveau_garde ON public.ent_ecole_classe_niveau;
CREATE TRIGGER ent_ecole_classe_niveau_garde
    BEFORE INSERT ON public.ent_ecole_classe_niveau
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_ecole_classe_niveau();

-- Effectifs par classe et par niveau (affectations en cours). Sans identité.
-- La vue d'effectifs lit les affectations du socle 5 : elle est posée au lot E50-4 (ONDE).

SELECT ent_rls_poser(ARRAY['ent_ecole_profil', 'ent_ecole_classe_niveau']);
