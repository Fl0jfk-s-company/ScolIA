-- 2902 — Socle 45 (CDI), lot BIB2 : catégories d'emprunteurs, règles par nature, cartes à jeton (`45_CDI.md` §10.1, §25).
-- R-CDI9 : la carte porte un jeton opaque révocable ; seule son empreinte (sel d'établissement + SHA-256) est stockée.
-- Additive et rejouable. Règle 38 : en fin de tableau MIGRATIONS ; RLS par `ent_rls_poser`.

CREATE TABLE IF NOT EXISTS public.ent_pret_categorie (
    id                UUID PRIMARY KEY,
    etablissement_id  UUID NOT NULL,
    code              TEXT NOT NULL,
    libelle           TEXT NOT NULL,
    max_documents     INTEGER NOT NULL,
    duree_jours       INTEGER NOT NULL,
    prolongations     INTEGER NOT NULL,
    reservation       BOOLEAN NOT NULL DEFAULT true,
    version           INTEGER NOT NULL DEFAULT 1,
    cree_le           TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le        TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_pret_categorie_code_chk CHECK (code IN ('eleve_college', 'eleve_lycee', 'eleve_interne', 'personnel', 'intervenant')),
    CONSTRAINT ent_pret_categorie_bornes_chk CHECK (
        max_documents BETWEEN 0 AND 100 AND duree_jours BETWEEN 1 AND 365 AND prolongations BETWEEN 0 AND 10),
    CONSTRAINT ent_pret_categorie_etab_id_uniq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_pret_categorie_code_uniq UNIQUE (etablissement_id, code)
);

CREATE TABLE IF NOT EXISTS public.ent_pret_regle_nature (
    id                UUID PRIMARY KEY,
    etablissement_id  UUID NOT NULL,
    categorie_id      UUID NOT NULL,
    nature_code       TEXT NOT NULL,
    duree_jours       INTEGER,
    pretable          BOOLEAN NOT NULL DEFAULT true,
    cree_le           TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le        TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_pret_regle_nature_duree_chk CHECK (duree_jours IS NULL OR duree_jours BETWEEN 1 AND 365),
    CONSTRAINT ent_pret_regle_nature_uniq UNIQUE (etablissement_id, categorie_id, nature_code),
    CONSTRAINT ent_pret_regle_nature_categorie_fkey FOREIGN KEY (etablissement_id, categorie_id)
        REFERENCES public.ent_pret_categorie (etablissement_id, id)
);

CREATE TABLE IF NOT EXISTS public.ent_pret_carte (
    id                UUID PRIMARY KEY,
    etablissement_id  UUID NOT NULL,
    personne_id       UUID NOT NULL REFERENCES public.ent_personne (id),
    categorie_id      UUID NOT NULL,
    jeton_empreinte   TEXT NOT NULL,
    emise_le          TIMESTAMPTZ NOT NULL DEFAULT now(),
    emise_par         UUID,
    revoquee_le       TIMESTAMPTZ,
    cree_le           TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le        TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_pret_carte_etab_id_uniq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_pret_carte_jeton_uniq UNIQUE (etablissement_id, jeton_empreinte),
    CONSTRAINT ent_pret_carte_categorie_fkey FOREIGN KEY (etablissement_id, categorie_id)
        REFERENCES public.ent_pret_categorie (etablissement_id, id)
);
-- Une seule carte active par personne.
CREATE UNIQUE INDEX IF NOT EXISTS ent_pret_carte_active_uq ON public.ent_pret_carte (etablissement_id, personne_id) WHERE revoquee_le IS NULL;

-- Une carte ne se supprime pas et son jeton ne change pas : seule la révocation (une fois) s'écrit.
CREATE OR REPLACE FUNCTION public.ent_trg_pret_carte_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'CDI : une carte ne se supprime pas (la révoquer)' USING ERRCODE = 'check_violation';
    END IF;
    IF (NEW.id, NEW.etablissement_id, NEW.personne_id, NEW.jeton_empreinte, NEW.emise_le)
       IS DISTINCT FROM (OLD.id, OLD.etablissement_id, OLD.personne_id, OLD.jeton_empreinte, OLD.emise_le) THEN
        RAISE EXCEPTION 'CDI : seule la catégorie et la révocation d''une carte s''écrivent' USING ERRCODE = 'check_violation';
    END IF;
    IF OLD.revoquee_le IS NOT NULL AND NEW.revoquee_le IS DISTINCT FROM OLD.revoquee_le THEN
        RAISE EXCEPTION 'CDI : une révocation ne se défait pas' USING ERRCODE = 'check_violation';
    END IF;
    RETURN NEW;
END
$$;
DROP TRIGGER IF EXISTS ent_pret_carte_garde ON public.ent_pret_carte;
CREATE TRIGGER ent_pret_carte_garde BEFORE UPDATE OR DELETE ON public.ent_pret_carte
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_pret_carte_garde();

SELECT ent_rls_poser(ARRAY['ent_pret_categorie', 'ent_pret_regle_nature', 'ent_pret_carte']);
