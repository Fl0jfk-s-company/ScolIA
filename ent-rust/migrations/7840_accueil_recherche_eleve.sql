-- Socle 14 (accueil, sorties et sûreté) : procédure « élève introuvable » — migration 7840.
-- Réf. : docs/socles/14_ACCUEIL_SURETE.md (R-AC30 à R-AC33) ; note : docs/socles/migrations/7840.md.
--
-- `ent_accueil_recherche` : une recherche ouverte depuis un appel, le portail ou autre ; close une seule fois, puis figée.
-- `ent_accueil_recherche_etape` : étapes horodatées, ajout seul. Les alertes sont SIMULÉES : aucune table d'envoi.
-- Additive et rejouable (E8).

CREATE TABLE IF NOT EXISTS public.ent_accueil_recherche (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    eleve_id UUID NOT NULL REFERENCES public.ent_eleve (id),
    origine TEXT NOT NULL,
    signale_par UUID NOT NULL REFERENCES public.ent_user (id),
    signale_le TIMESTAMPTZ NOT NULL,
    cloture_le TIMESTAMPTZ,
    cloture_par UUID REFERENCES public.ent_user (id),
    issue TEXT,
    compte_rendu TEXT,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_accueil_recherche_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_accueil_recherche_origine_chk CHECK (origine IN ('appel', 'portail', 'autre')),
    CONSTRAINT ent_accueil_recherche_issue_chk CHECK (issue IS NULL OR issue IN (
        'retrouve', 'sortie_autorisee', 'avec_la_famille', 'autorites_saisies', 'fausse_alerte')),
    CONSTRAINT ent_accueil_recherche_cloture_chk CHECK (
        (cloture_le IS NULL) = (cloture_par IS NULL) AND (cloture_le IS NULL) = (issue IS NULL)),
    CONSTRAINT ent_accueil_recherche_texte_chk CHECK (compte_rendu IS NULL OR char_length(compte_rendu) <= 1000)
);
CREATE INDEX IF NOT EXISTS ent_accueil_recherche_idx
    ON public.ent_accueil_recherche (etablissement_id, signale_le DESC);

CREATE TABLE IF NOT EXISTS public.ent_accueil_recherche_etape (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    recherche_id UUID NOT NULL,
    code TEXT NOT NULL,
    note TEXT NOT NULL DEFAULT '',
    fait_par UUID NOT NULL REFERENCES public.ent_user (id),
    fait_le TIMESTAMPTZ NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_accueil_recherche_etape_fk FOREIGN KEY (etablissement_id, recherche_id)
        REFERENCES public.ent_accueil_recherche (etablissement_id, id),
    CONSTRAINT ent_accueil_recherche_etape_texte_chk CHECK (char_length(code) <= 40 AND char_length(note) <= 500)
);
CREATE INDEX IF NOT EXISTS ent_accueil_recherche_etape_idx
    ON public.ent_accueil_recherche_etape (etablissement_id, recherche_id, fait_le);

-- Recherche : jamais supprimée ; figée une fois close.
CREATE OR REPLACE FUNCTION public.ent_accueil_recherche_garde() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp AS $$
BEGIN
    IF TG_OP = 'DELETE' OR TG_OP = 'TRUNCATE' THEN
        RAISE EXCEPTION 'une recherche d''élève ne se supprime pas' USING ERRCODE = 'check_violation';
    END IF;
    IF OLD.cloture_le IS NOT NULL THEN
        RAISE EXCEPTION 'recherche close : non modifiable' USING ERRCODE = 'check_violation';
    END IF;
    RETURN NEW;
END $$;
DROP TRIGGER IF EXISTS ent_accueil_recherche_garde ON public.ent_accueil_recherche;
CREATE TRIGGER ent_accueil_recherche_garde BEFORE UPDATE OR DELETE ON public.ent_accueil_recherche
    FOR EACH ROW EXECUTE FUNCTION public.ent_accueil_recherche_garde();
DROP TRIGGER IF EXISTS ent_accueil_recherche_sans_truncate ON public.ent_accueil_recherche;
CREATE TRIGGER ent_accueil_recherche_sans_truncate BEFORE TRUNCATE ON public.ent_accueil_recherche
    FOR EACH STATEMENT EXECUTE FUNCTION public.ent_accueil_recherche_garde();

DROP TRIGGER IF EXISTS ent_accueil_recherche_etape_ajout_seul ON public.ent_accueil_recherche_etape;
CREATE TRIGGER ent_accueil_recherche_etape_ajout_seul BEFORE UPDATE OR DELETE ON public.ent_accueil_recherche_etape
    FOR EACH ROW EXECUTE FUNCTION public.ent_accueil_ajout_seul();
DROP TRIGGER IF EXISTS ent_accueil_recherche_etape_sans_truncate ON public.ent_accueil_recherche_etape;
CREATE TRIGGER ent_accueil_recherche_etape_sans_truncate BEFORE TRUNCATE ON public.ent_accueil_recherche_etape
    FOR EACH STATEMENT EXECUTE FUNCTION public.ent_accueil_ajout_seul();

SELECT public.ent_rls_poser(ARRAY['ent_accueil_recherche', 'ent_accueil_recherche_etape']);
