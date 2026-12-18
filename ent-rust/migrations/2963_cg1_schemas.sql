-- 2963 — Socle 48 (comptabilité), lot CG1 : schémas comptables versionnés (`48_COMPTABILITE.md` §9.2, R-CG1, R-CG6, D-048 :
-- schémas livrés et maintenus par ScolIA, jamais un schéma libre ; l'établissement n'en choisit que les variantes). Un schéma
-- ne se modifie pas : une nouvelle version le remplace à une date, l'ancienne reçoit sa date de fin. Additive et rejouable.
CREATE TABLE IF NOT EXISTS public.ent_cg_schema (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    entite_id UUID NOT NULL,
    type_fait TEXT NOT NULL CHECK (type_fait ~ '^[a-z0-9_]{3,60}$'),
    libelle TEXT NOT NULL CHECK (length(btrim(libelle)) BETWEEN 1 AND 160),
    -- Type de journal où naît l'écriture (le journal de l'entité de ce type, ou le code que le fait désigne).
    journal_type TEXT NOT NULL CHECK (journal_type IN ('ventes', 'achats', 'banque', 'caisse', 'od', 'paie', 'a_nouveaux', 'cabinet')),
    version INT NOT NULL CHECK (version >= 1),
    du DATE NOT NULL,
    au DATE,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_cg_schema_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_cg_schema_version_uq UNIQUE (etablissement_id, entite_id, type_fait, version),
    CONSTRAINT ent_cg_schema_entite_fk FOREIGN KEY (etablissement_id, entite_id)
        REFERENCES public.ent_cg_entite (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_cg_schema_dates_chk CHECK (au IS NULL OR au >= du)
);
DO $$ BEGIN
    ALTER TABLE public.ent_cg_schema ADD CONSTRAINT ent_cg_schema_pas_de_chevauchement
        EXCLUDE USING gist (etablissement_id WITH =, entite_id WITH =, type_fait WITH =, daterange(du, au, '[]') WITH &&);
EXCEPTION WHEN duplicate_object OR duplicate_table THEN NULL; END $$;

CREATE TABLE IF NOT EXISTS public.ent_cg_schema_ligne (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    schema_id UUID NOT NULL,
    ordre SMALLINT NOT NULL CHECK (ordre >= 1),
    -- Rôle du montant dans le fait (« ttc », « produit », « tva »…) : le domaine fournit des montants par rôle.
    role_montant TEXT NOT NULL CHECK (role_montant ~ '^[a-z0-9_]{2,40}$'),
    sens TEXT NOT NULL CHECK (sens IN ('D', 'C')),
    -- `fixe` : compte du schéma ; `fait` : compte fourni par le domaine (article, catégorie d'achat) ; `tiers` : compte
    -- collectif du tiers (411, 401…).
    source_compte TEXT NOT NULL CHECK (source_compte IN ('fixe', 'fait', 'tiers')),
    compte_id UUID,
    optionnel BOOLEAN NOT NULL DEFAULT false,
    CONSTRAINT ent_cg_schema_ligne_ordre_uq UNIQUE (etablissement_id, schema_id, ordre),
    CONSTRAINT ent_cg_schema_ligne_schema_fk FOREIGN KEY (etablissement_id, schema_id)
        REFERENCES public.ent_cg_schema (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_cg_schema_ligne_compte_fk FOREIGN KEY (etablissement_id, compte_id)
        REFERENCES public.ent_cg_compte (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_cg_schema_ligne_fixe_chk CHECK ((source_compte = 'fixe') = (compte_id IS NOT NULL))
);

-- Les lignes d'un schéma sont en ajout seul ; le schéma n'accepte que la pose de sa date de fin.
CREATE OR REPLACE FUNCTION public.ent_trg_cg_schema_fige() RETURNS trigger AS $$
BEGIN
    IF TG_TABLE_NAME = 'ent_cg_schema_ligne' THEN
        RAISE EXCEPTION 'schéma comptable : les lignes ne se modifient pas (nouvelle version)';
    END IF;
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'schéma comptable : suppression refusée (nouvelle version)';
    END IF;
    IF NEW.type_fait <> OLD.type_fait OR NEW.version <> OLD.version OR NEW.du <> OLD.du OR NEW.journal_type <> OLD.journal_type
       OR NEW.entite_id <> OLD.entite_id OR OLD.au IS NOT NULL THEN
        RAISE EXCEPTION 'schéma comptable : seul la date de fin d''une version ouverte se pose';
    END IF;
    RETURN NEW;
END
$$ LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp;
DROP TRIGGER IF EXISTS ent_cg_schema_fige ON public.ent_cg_schema;
CREATE TRIGGER ent_cg_schema_fige BEFORE UPDATE OR DELETE ON public.ent_cg_schema
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_cg_schema_fige();
DROP TRIGGER IF EXISTS ent_cg_schema_ligne_fige ON public.ent_cg_schema_ligne;
CREATE TRIGGER ent_cg_schema_ligne_fige BEFORE UPDATE OR DELETE ON public.ent_cg_schema_ligne
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_cg_schema_fige();

SELECT ent_rls_poser(ARRAY['ent_cg_schema', 'ent_cg_schema_ligne']);
