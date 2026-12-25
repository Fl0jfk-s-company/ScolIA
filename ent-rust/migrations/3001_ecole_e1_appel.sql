-- 3001 — Socle 50 (premier degré), lot E50-1 : appel par demi-journée.
-- Réf. : docs/socles/50_PREMIER_DEGRE.md §5. Additive et rejouable. Règle 38 : en fin de tableau MIGRATIONS ; RLS par
-- `ent_rls_poser` ; fonctions avec `SET search_path`, relations qualifiées `public.` ; aucun JSON (D-036).

CREATE TABLE IF NOT EXISTS public.ent_ecole_appel (
    id                UUID PRIMARY KEY,
    etablissement_id  UUID NOT NULL,
    classe_id         UUID NOT NULL,
    jour              DATE NOT NULL,
    demi_journee      TEXT NOT NULL,
    ouvert_par        UUID NOT NULL,
    cloture_le        TIMESTAMPTZ,
    cloture_par       UUID,
    cree_le           TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_ecole_appel_dj_chk CHECK (demi_journee IN ('matin', 'apres_midi')),
    CONSTRAINT ent_ecole_appel_cloture_chk CHECK ((cloture_le IS NULL) = (cloture_par IS NULL)),
    CONSTRAINT ent_ecole_appel_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_ecole_appel_seance_uq UNIQUE (etablissement_id, classe_id, jour, demi_journee),
    CONSTRAINT ent_ecole_appel_classe_fk FOREIGN KEY (etablissement_id, classe_id)
        REFERENCES public.ent_classe (etablissement_id, id) ON DELETE RESTRICT
);

CREATE TABLE IF NOT EXISTS public.ent_ecole_appel_ligne (
    etablissement_id  UUID NOT NULL,
    appel_id          UUID NOT NULL,
    eleve_id          UUID NOT NULL,
    statut            TEXT NOT NULL,
    heure_arrivee     TIME,
    motif             TEXT NOT NULL DEFAULT 'inconnu',
    saisi_par         UUID NOT NULL,
    modifie_le        TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (etablissement_id, appel_id, eleve_id),
    CONSTRAINT ent_ecole_appel_ligne_statut_chk CHECK (statut IN ('present', 'absent', 'retard')),
    CONSTRAINT ent_ecole_appel_ligne_motif_chk CHECK (
        motif IN ('inconnu', 'maladie', 'rdv_medical', 'famille', 'transport', 'intemperies', 'autre')),
    CONSTRAINT ent_ecole_appel_ligne_heure_chk CHECK ((statut = 'retard') = (heure_arrivee IS NOT NULL)),
    CONSTRAINT ent_ecole_appel_ligne_appel_fk FOREIGN KEY (etablissement_id, appel_id)
        REFERENCES public.ent_ecole_appel (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_ecole_appel_ligne_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_ecole_appel_ligne_eleve_idx
    ON public.ent_ecole_appel_ligne (etablissement_id, eleve_id);

-- Journal en ajout seul : ouverture, clôture, réouverture (avec motif codé), appel fait à la place de l'enseignant.
CREATE TABLE IF NOT EXISTS public.ent_ecole_appel_journal (
    id                UUID PRIMARY KEY,
    etablissement_id  UUID NOT NULL,
    appel_id          UUID NOT NULL,
    action            TEXT NOT NULL,
    motif             TEXT,
    par_user_id       UUID NOT NULL,
    cree_le           TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_ecole_appel_journal_action_chk CHECK (action IN ('ouverture', 'cloture', 'reouverture')),
    CONSTRAINT ent_ecole_appel_journal_motif_chk CHECK (
        motif IS NULL OR motif IN ('erreur_saisie', 'information_tardive', 'demande_famille', 'autre')),
    CONSTRAINT ent_ecole_appel_journal_reouv_chk CHECK ((action = 'reouverture') = (motif IS NOT NULL)),
    CONSTRAINT ent_ecole_appel_journal_appel_fk FOREIGN KEY (etablissement_id, appel_id)
        REFERENCES public.ent_ecole_appel (etablissement_id, id) ON DELETE RESTRICT
);

CREATE OR REPLACE FUNCTION public.ent_trg_ecole_appel_journal_seul() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    RAISE EXCEPTION 'journal de l''appel : ajout seul' USING ERRCODE = 'check_violation';
END
$$;
DROP TRIGGER IF EXISTS ent_ecole_appel_journal_seul ON public.ent_ecole_appel_journal;
CREATE TRIGGER ent_ecole_appel_journal_seul
    BEFORE UPDATE OR DELETE ON public.ent_ecole_appel_journal
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_ecole_appel_journal_seul();
DROP TRIGGER IF EXISTS ent_ecole_appel_journal_sans_truncate ON public.ent_ecole_appel_journal;
CREATE TRIGGER ent_ecole_appel_journal_sans_truncate
    BEFORE TRUNCATE ON public.ent_ecole_appel_journal
    FOR EACH STATEMENT EXECUTE FUNCTION public.ent_trg_ecole_appel_journal_seul();

-- Une séance d'appel ne se supprime pas ; son identité ne change pas.
CREATE OR REPLACE FUNCTION public.ent_trg_ecole_appel_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'appel : une séance ne se supprime pas' USING ERRCODE = 'check_violation';
    END IF;
    IF (NEW.id, NEW.etablissement_id, NEW.classe_id, NEW.jour, NEW.demi_journee, NEW.ouvert_par, NEW.cree_le)
       IS DISTINCT FROM
       (OLD.id, OLD.etablissement_id, OLD.classe_id, OLD.jour, OLD.demi_journee, OLD.ouvert_par, OLD.cree_le) THEN
        RAISE EXCEPTION 'appel : seule la clôture change' USING ERRCODE = 'check_violation';
    END IF;
    RETURN NEW;
END
$$;
DROP TRIGGER IF EXISTS ent_ecole_appel_garde ON public.ent_ecole_appel;
CREATE TRIGGER ent_ecole_appel_garde
    BEFORE UPDATE OR DELETE ON public.ent_ecole_appel
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_ecole_appel_garde();

-- Les lignes d'un appel clôturé ne changent pas (on rouvre, avec motif, au journal) ; une ligne ne se supprime pas.
CREATE OR REPLACE FUNCTION public.ent_trg_ecole_appel_ligne_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
DECLARE
    v_cloture TIMESTAMPTZ;
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'appel : une ligne ne se supprime pas' USING ERRCODE = 'check_violation';
    END IF;
    -- Fusion de deux fiches d'élève : seul le repointage de `eleve_id` est permis (drapeau posé par la fusion).
    IF TG_OP = 'UPDATE' AND public.ent_fusion_en_cours()
       AND (to_jsonb(NEW) - 'eleve_id') = (to_jsonb(OLD) - 'eleve_id') THEN
        RETURN NEW;
    END IF;
    SELECT cloture_le INTO v_cloture FROM public.ent_ecole_appel
     WHERE etablissement_id = NEW.etablissement_id AND id = NEW.appel_id;
    IF v_cloture IS NOT NULL THEN
        RAISE EXCEPTION 'appel clôturé : le rouvrir d''abord' USING ERRCODE = 'check_violation';
    END IF;
    RETURN NEW;
END
$$;
DROP TRIGGER IF EXISTS ent_ecole_appel_ligne_garde ON public.ent_ecole_appel_ligne;
CREATE TRIGGER ent_ecole_appel_ligne_garde
    BEFORE INSERT OR UPDATE OR DELETE ON public.ent_ecole_appel_ligne
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_ecole_appel_ligne_garde();

SELECT ent_rls_poser(ARRAY['ent_ecole_appel', 'ent_ecole_appel_ligne', 'ent_ecole_appel_journal']);
