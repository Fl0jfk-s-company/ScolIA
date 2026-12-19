-- 2809 — Socle 40, lot R5 (menus), deuxième tranche : menus par jour et service, versions, options, lignes.
--
-- Un menu est la liste ordonnée de plats d'un service un jour donné. Il a des VERSIONS : brouillon, publié,
-- remplacé. Une version publiée ne se modifie plus (déclencheur) : on crée une nouvelle version avec un motif
-- codé (rupture, livraison, erreur, autre), l'ancienne passe à « remplacé ». Le registre des versions est
-- conservé (D. 230-26). Aucun texte libre, aucune donnée sur une personne.
-- Additive. Règle 38 : en fin de tableau MIGRATIONS ; fonctions avec `search_path`.

CREATE TABLE IF NOT EXISTS public.ent_repas_menu (
    id                UUID PRIMARY KEY,
    etablissement_id  UUID NOT NULL,
    activite_id       UUID NOT NULL,
    jour              DATE NOT NULL,
    cree_le           TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_repas_menu_etab_id_uniq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_repas_menu_service_jour_uniq UNIQUE (etablissement_id, activite_id, jour),
    CONSTRAINT ent_repas_menu_activite_fkey
        FOREIGN KEY (etablissement_id, activite_id) REFERENCES public.ent_repas_activite (etablissement_id, id)
);

CREATE TABLE IF NOT EXISTS public.ent_repas_menu_version (
    id                  UUID PRIMARY KEY,
    etablissement_id    UUID NOT NULL,
    menu_id             UUID NOT NULL,
    version             SMALLINT NOT NULL,
    etat                TEXT NOT NULL DEFAULT 'brouillon',
    publie_le           TIMESTAMPTZ,
    publie_par          UUID,
    motif_modification  TEXT,
    cree_le             TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_repas_menu_version_etat_chk CHECK (etat IN ('brouillon', 'publie', 'remplace')),
    CONSTRAINT ent_repas_menu_version_motif_chk CHECK (
        motif_modification IS NULL OR motif_modification IN ('rupture', 'livraison', 'erreur', 'autre')),
    CONSTRAINT ent_repas_menu_version_publie_chk CHECK ((etat = 'brouillon') = (publie_le IS NULL)),
    CONSTRAINT ent_repas_menu_version_etab_id_uniq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_repas_menu_version_num_uniq UNIQUE (etablissement_id, menu_id, version),
    CONSTRAINT ent_repas_menu_version_menu_fkey
        FOREIGN KEY (etablissement_id, menu_id) REFERENCES public.ent_repas_menu (etablissement_id, id)
);

-- Au plus un brouillon et au plus une version publiée par menu.
CREATE UNIQUE INDEX IF NOT EXISTS ent_repas_menu_version_brouillon_uq
    ON public.ent_repas_menu_version (etablissement_id, menu_id) WHERE etat = 'brouillon';
CREATE UNIQUE INDEX IF NOT EXISTS ent_repas_menu_version_publie_uq
    ON public.ent_repas_menu_version (etablissement_id, menu_id) WHERE etat = 'publie';

CREATE TABLE IF NOT EXISTS public.ent_repas_menu_option (
    id                UUID PRIMARY KEY,
    etablissement_id  UUID NOT NULL,
    menu_version_id   UUID NOT NULL,
    code              TEXT NOT NULL,
    CONSTRAINT ent_repas_menu_option_code_chk CHECK (code IN ('a', 'b', 'vegetarien', 'defaut')),
    CONSTRAINT ent_repas_menu_option_etab_id_uniq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_repas_menu_option_uniq UNIQUE (etablissement_id, menu_version_id, code),
    CONSTRAINT ent_repas_menu_option_version_fkey
        FOREIGN KEY (etablissement_id, menu_version_id) REFERENCES public.ent_repas_menu_version (etablissement_id, id)
);

CREATE TABLE IF NOT EXISTS public.ent_repas_menu_ligne (
    id                UUID PRIMARY KEY,
    etablissement_id  UUID NOT NULL,
    menu_version_id   UUID NOT NULL,
    option_id         UUID,
    plat_id           UUID NOT NULL,
    rang              SMALLINT NOT NULL,
    CONSTRAINT ent_repas_menu_ligne_rang_chk CHECK (rang >= 1),
    CONSTRAINT ent_repas_menu_ligne_version_fkey
        FOREIGN KEY (etablissement_id, menu_version_id) REFERENCES public.ent_repas_menu_version (etablissement_id, id),
    CONSTRAINT ent_repas_menu_ligne_option_fkey
        FOREIGN KEY (etablissement_id, option_id) REFERENCES public.ent_repas_menu_option (etablissement_id, id),
    CONSTRAINT ent_repas_menu_ligne_plat_fkey
        FOREIGN KEY (etablissement_id, plat_id) REFERENCES public.ent_repas_plat (etablissement_id, id)
);

CREATE INDEX IF NOT EXISTS ent_repas_menu_ligne_version_idx
    ON public.ent_repas_menu_ligne (etablissement_id, menu_version_id, rang);
CREATE INDEX IF NOT EXISTS ent_repas_menu_ligne_plat_idx
    ON public.ent_repas_menu_ligne (etablissement_id, plat_id);

-- Une version publiée ou remplacée est figée : ni ligne, ni option ne s'y ajoute ni ne s'y modifie ; la version
-- elle-même ne fait que passer de « brouillon » à « publié » puis de « publié » à « remplacé ». Rien ne se supprime
-- hors brouillon.
CREATE OR REPLACE FUNCTION public.ent_trg_repas_menu_fige() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
DECLARE
    v_etat TEXT;
    v_id UUID;
BEGIN
    IF TG_TABLE_NAME = 'ent_repas_menu_version' THEN
        IF TG_OP = 'DELETE' THEN
            IF OLD.etat <> 'brouillon' THEN
                RAISE EXCEPTION 'menu : une version publiée ne se supprime pas' USING ERRCODE = 'check_violation';
            END IF;
            RETURN OLD;
        END IF;
        IF TG_OP = 'UPDATE' THEN
            IF (NEW.id, NEW.etablissement_id, NEW.menu_id, NEW.version, NEW.cree_le)
               IS DISTINCT FROM (OLD.id, OLD.etablissement_id, OLD.menu_id, OLD.version, OLD.cree_le) THEN
                RAISE EXCEPTION 'menu : identité de version figée' USING ERRCODE = 'check_violation';
            END IF;
            IF NOT ((OLD.etat = 'brouillon' AND NEW.etat IN ('brouillon', 'publie'))
                    OR (OLD.etat = 'publie' AND NEW.etat IN ('publie', 'remplace'))
                    OR (OLD.etat = 'remplace' AND NEW.etat = 'remplace')) THEN
                RAISE EXCEPTION 'menu : transition d''état interdite' USING ERRCODE = 'check_violation';
            END IF;
            IF OLD.etat <> 'brouillon' AND (NEW.publie_le IS DISTINCT FROM OLD.publie_le
                                            OR NEW.publie_par IS DISTINCT FROM OLD.publie_par
                                            OR NEW.motif_modification IS DISTINCT FROM OLD.motif_modification) THEN
                RAISE EXCEPTION 'menu : publication figée' USING ERRCODE = 'check_violation';
            END IF;
        END IF;
        RETURN NEW;
    END IF;
    -- Lignes et options : seule une version « brouillon » bouge.
    v_id := CASE WHEN TG_OP = 'DELETE' THEN OLD.menu_version_id ELSE NEW.menu_version_id END;
    SELECT etat INTO v_etat FROM public.ent_repas_menu_version WHERE id = v_id;
    IF v_etat IS NOT NULL AND v_etat <> 'brouillon' THEN
        RAISE EXCEPTION 'menu : une version publiée ne se modifie pas (créer une nouvelle version)'
            USING ERRCODE = 'check_violation';
    END IF;
    RETURN CASE WHEN TG_OP = 'DELETE' THEN OLD ELSE NEW END;
END
$$;

DROP TRIGGER IF EXISTS ent_repas_menu_version_fige ON public.ent_repas_menu_version;
CREATE TRIGGER ent_repas_menu_version_fige
    BEFORE UPDATE OR DELETE ON public.ent_repas_menu_version
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_repas_menu_fige();
DROP TRIGGER IF EXISTS ent_repas_menu_option_fige ON public.ent_repas_menu_option;
CREATE TRIGGER ent_repas_menu_option_fige
    BEFORE INSERT OR UPDATE OR DELETE ON public.ent_repas_menu_option
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_repas_menu_fige();
DROP TRIGGER IF EXISTS ent_repas_menu_ligne_fige ON public.ent_repas_menu_ligne;
CREATE TRIGGER ent_repas_menu_ligne_fige
    BEFORE INSERT OR UPDATE OR DELETE ON public.ent_repas_menu_ligne
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_repas_menu_fige();

SELECT ent_rls_poser(ARRAY['ent_repas_menu', 'ent_repas_menu_version', 'ent_repas_menu_option', 'ent_repas_menu_ligne']);
