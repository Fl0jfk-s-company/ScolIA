-- 3003 — Socle 50 (premier degré), lot E50-2 : cahier journal.
-- Réf. : docs/socles/50_PREMIER_DEGRE.md §3 (E50-2). Additive et rejouable. Règle 38 : fin de tableau ; RLS par
-- `ent_rls_poser` ; fonctions avec `SET search_path`, relations qualifiées `public.` ; aucun JSON (D-036).
-- Le cahier journal décrit l'enseignement (domaines, séquences), jamais un enfant : aucun élève n'y est référencé.

CREATE TABLE IF NOT EXISTS public.ent_ecole_cahier_journal (
    id                UUID PRIMARY KEY,
    etablissement_id  UUID NOT NULL,
    classe_id         UUID NOT NULL,
    jour              DATE NOT NULL,
    cree_par          UUID NOT NULL,
    visa_le           TIMESTAMPTZ,
    visa_par          UUID,
    cree_le           TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_ecole_cj_visa_chk CHECK ((visa_le IS NULL) = (visa_par IS NULL)),
    CONSTRAINT ent_ecole_cj_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_ecole_cj_jour_uq UNIQUE (etablissement_id, classe_id, jour),
    CONSTRAINT ent_ecole_cj_classe_fk FOREIGN KEY (etablissement_id, classe_id)
        REFERENCES public.ent_classe (etablissement_id, id) ON DELETE RESTRICT
);

CREATE TABLE IF NOT EXISTS public.ent_ecole_cahier_entree (
    id                UUID PRIMARY KEY,
    etablissement_id  UUID NOT NULL,
    journal_id        UUID NOT NULL,
    rang              SMALLINT NOT NULL,
    demi_journee      TEXT NOT NULL,
    domaine           TEXT NOT NULL,
    contenu           TEXT NOT NULL,
    ecrit_par         UUID NOT NULL,
    modifie_le        TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_ecole_ce_dj_chk CHECK (demi_journee IN ('matin', 'apres_midi')),
    CONSTRAINT ent_ecole_ce_domaine_chk CHECK (domaine IN (
        'langage', 'francais', 'mathematiques', 'langues_vivantes', 'eps', 'arts', 'emc', 'sciences',
        'histoire_geographie', 'explorer_le_monde', 'numerique', 'vie_de_classe', 'autre')),
    CONSTRAINT ent_ecole_ce_contenu_chk CHECK (char_length(btrim(contenu)) BETWEEN 1 AND 2000),
    CONSTRAINT ent_ecole_ce_rang_chk CHECK (rang BETWEEN 1 AND 40),
    CONSTRAINT ent_ecole_ce_rang_uq UNIQUE (etablissement_id, journal_id, rang),
    CONSTRAINT ent_ecole_ce_journal_fk FOREIGN KEY (etablissement_id, journal_id)
        REFERENCES public.ent_ecole_cahier_journal (etablissement_id, id) ON DELETE RESTRICT
);

-- Une page visée est figée : plus d'entrée ajoutée, modifiée ni supprimée ; le visa ne se retire pas par SQL
-- direct, il se retire par une réouverture tracée (colonne `visa_*` remise à NULL par la fonction de service
-- seulement, jamais d'autre colonne). Une page ne se supprime pas.
CREATE OR REPLACE FUNCTION public.ent_trg_ecole_cj_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'cahier journal : une page ne se supprime pas' USING ERRCODE = 'check_violation';
    END IF;
    IF (NEW.id, NEW.etablissement_id, NEW.classe_id, NEW.jour, NEW.cree_par, NEW.cree_le)
       IS DISTINCT FROM (OLD.id, OLD.etablissement_id, OLD.classe_id, OLD.jour, OLD.cree_par, OLD.cree_le) THEN
        RAISE EXCEPTION 'cahier journal : seul le visa change' USING ERRCODE = 'check_violation';
    END IF;
    RETURN NEW;
END
$$;
DROP TRIGGER IF EXISTS ent_ecole_cj_garde ON public.ent_ecole_cahier_journal;
CREATE TRIGGER ent_ecole_cj_garde BEFORE UPDATE OR DELETE ON public.ent_ecole_cahier_journal
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_ecole_cj_garde();

CREATE OR REPLACE FUNCTION public.ent_trg_ecole_ce_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
DECLARE
    v_journal UUID;
    v_visa TIMESTAMPTZ;
BEGIN
    v_journal := CASE WHEN TG_OP = 'DELETE' THEN OLD.journal_id ELSE NEW.journal_id END;
    SELECT visa_le INTO v_visa FROM public.ent_ecole_cahier_journal
     WHERE etablissement_id = CASE WHEN TG_OP = 'DELETE' THEN OLD.etablissement_id ELSE NEW.etablissement_id END
       AND id = v_journal;
    IF v_visa IS NOT NULL THEN
        RAISE EXCEPTION 'cahier journal : page visée, la rouvrir d''abord' USING ERRCODE = 'check_violation';
    END IF;
    IF TG_OP = 'DELETE' THEN
        RETURN OLD;
    END IF;
    RETURN NEW;
END
$$;
DROP TRIGGER IF EXISTS ent_ecole_ce_garde ON public.ent_ecole_cahier_entree;
CREATE TRIGGER ent_ecole_ce_garde BEFORE INSERT OR UPDATE OR DELETE ON public.ent_ecole_cahier_entree
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_ecole_ce_garde();

SELECT ent_rls_poser(ARRAY['ent_ecole_cahier_journal', 'ent_ecole_cahier_entree']);
