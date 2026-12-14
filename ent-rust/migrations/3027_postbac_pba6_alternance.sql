-- 3027 — Socle 51 (post-bac et apprentissage), lot PBA6 (partie « calendrier ») : calendrier d'alternance d'un groupe, versionné, figé à la
-- publication, et exceptions individuelles (`docs/socles/51_POST_BAC_APPRENTISSAGE.md` §13.1, §25 ; PBA-170 à PBA-172, PBA-174 ;
-- R-PBA10, R-PBA15). Les heures réalisées, l'information de l'employeur et les attestations dépendent du contrat (PBA7) et
-- viendront avec lui. Aucune colonne JSON ni tableau. Additive et rejouable ; les fonctions fixent leur `search_path`.

CREATE UNIQUE INDEX IF NOT EXISTS ent_groupe_id_etab_alt_uq ON public.ent_groupe (id, etablissement_id);

CREATE TABLE IF NOT EXISTS public.ent_alternance_calendrier (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    groupe_id UUID NOT NULL,
    annee_id UUID NOT NULL REFERENCES public.ent_annee_scolaire (id),
    libelle TEXT NOT NULL CHECK (char_length(btrim(libelle)) BETWEEN 1 AND 120),
    version INT NOT NULL CHECK (version >= 1),
    publie_le TIMESTAMPTZ,
    cree_par_user_id UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_alternance_calendrier_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_alternance_calendrier_version_uq UNIQUE (etablissement_id, groupe_id, annee_id, version),
    CONSTRAINT ent_alternance_calendrier_groupe_fk FOREIGN KEY (groupe_id, etablissement_id)
        REFERENCES public.ent_groupe (id, etablissement_id) ON DELETE RESTRICT
);
-- Une seule version en préparation par groupe et année.
CREATE UNIQUE INDEX IF NOT EXISTS ent_alternance_calendrier_brouillon_uq
    ON public.ent_alternance_calendrier (etablissement_id, groupe_id, annee_id) WHERE publie_le IS NULL;

CREATE TABLE IF NOT EXISTS public.ent_alternance_jour (
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    calendrier_id UUID NOT NULL,
    jour DATE NOT NULL,
    lieu TEXT NOT NULL CHECK (lieu IN ('centre', 'entreprise', 'conge')),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (calendrier_id, jour),
    CONSTRAINT ent_alternance_jour_calendrier_fk FOREIGN KEY (etablissement_id, calendrier_id)
        REFERENCES public.ent_alternance_calendrier (etablissement_id, id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS public.ent_alternance_exception (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    eleve_id UUID NOT NULL,
    jour DATE NOT NULL,
    lieu TEXT NOT NULL CHECK (lieu IN ('centre', 'entreprise', 'conge')),
    motif TEXT NOT NULL CHECK (char_length(btrim(motif)) BETWEEN 1 AND 300),
    cree_par_user_id UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_alternance_exception_uq UNIQUE (etablissement_id, eleve_id, jour),
    CONSTRAINT ent_alternance_exception_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id) ON DELETE RESTRICT
);

-- Un calendrier publié est figé : ni jour ajouté, modifié ou retiré, ni dépublication ; seule une nouvelle version le remplace.
CREATE OR REPLACE FUNCTION public.ent_trg_alternance_fige() RETURNS trigger AS $$
DECLARE v_pub TIMESTAMPTZ; v_etab UUID; v_cal UUID;
BEGIN
    IF TG_TABLE_NAME = 'ent_alternance_calendrier' THEN
        IF TG_OP = 'DELETE' THEN
            IF OLD.publie_le IS NOT NULL THEN RAISE EXCEPTION 'calendrier d''alternance publié : suppression interdite'; END IF;
            RETURN OLD;
        END IF;
        IF OLD.publie_le IS NOT NULL AND (NEW.publie_le IS DISTINCT FROM OLD.publie_le OR NEW.libelle IS DISTINCT FROM OLD.libelle
            OR NEW.version IS DISTINCT FROM OLD.version OR NEW.groupe_id IS DISTINCT FROM OLD.groupe_id
            OR NEW.annee_id IS DISTINCT FROM OLD.annee_id) THEN
            RAISE EXCEPTION 'calendrier d''alternance publié : figé';
        END IF;
        RETURN NEW;
    END IF;
    v_etab := CASE WHEN TG_OP = 'DELETE' THEN OLD.etablissement_id ELSE NEW.etablissement_id END;
    v_cal := CASE WHEN TG_OP = 'DELETE' THEN OLD.calendrier_id ELSE NEW.calendrier_id END;
    SELECT c.publie_le INTO v_pub FROM public.ent_alternance_calendrier c WHERE c.etablissement_id = v_etab AND c.id = v_cal;
    IF v_pub IS NOT NULL THEN
        RAISE EXCEPTION 'calendrier d''alternance publié : ses jours sont figés';
    END IF;
    RETURN CASE WHEN TG_OP = 'DELETE' THEN OLD ELSE NEW END;
END
$$ LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp;

DROP TRIGGER IF EXISTS ent_alternance_calendrier_fige ON public.ent_alternance_calendrier;
CREATE TRIGGER ent_alternance_calendrier_fige BEFORE UPDATE OR DELETE ON public.ent_alternance_calendrier
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_alternance_fige();
DROP TRIGGER IF EXISTS ent_alternance_jour_fige ON public.ent_alternance_jour;
CREATE TRIGGER ent_alternance_jour_fige BEFORE INSERT OR UPDATE OR DELETE ON public.ent_alternance_jour
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_alternance_fige();

SELECT ent_rls_poser(ARRAY['ent_alternance_calendrier', 'ent_alternance_jour', 'ent_alternance_exception']);
