-- 3031 — Socle 51, lot PBA9 : suivi de l'apprenti en entreprise (visites, confirmation par le maître d'apprentissage), livret
-- d'apprentissage versionné (maître, formateur, apprenti), entretiens tripartites signés par trois, alertes de risque de rupture
-- (`docs/socles/51_POST_BAC_APPRENTISSAGE.md` §14.2, §20.8 ; PBA-220 à PBA-226 ; R-PBA16, R-PBA17, R-PBA18, R-PBA40).
-- Aucune colonne JSON ni tableau ; aucune donnée de santé ; additive et rejouable ; les fonctions fixent leur `search_path`.

-- ───────────────────────── 1. Visites en entreprise ─────────────────────────
CREATE TABLE IF NOT EXISTS public.ent_apprentissage_visite (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    contrat_id UUID NOT NULL,
    prevue_le TIMESTAMPTZ NOT NULL,
    lieu TEXT CHECK (lieu IS NULL OR char_length(btrim(lieu)) BETWEEN 1 AND 200),
    formateur_user_id UUID NOT NULL,
    etat TEXT NOT NULL DEFAULT 'planifiee' CHECK (etat IN ('planifiee', 'confirmee', 'realisee', 'annulee')),
    confirmee_le TIMESTAMPTZ,
    confirmee_par_lien_id UUID,
    realisee_le DATE,
    compte_rendu TEXT CHECK (compte_rendu IS NULL OR char_length(btrim(compte_rendu)) BETWEEN 1 AND 4000),
    -- Le compte rendu proposé par l'IA reste une proposition tant que le formateur ne l'a pas validé (R-PBA40).
    compte_rendu_propose_ia BOOLEAN NOT NULL DEFAULT false,
    cree_par_user_id UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_apprentissage_visite_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_apprentissage_visite_contrat_fk FOREIGN KEY (etablissement_id, contrat_id)
        REFERENCES public.ent_apprentissage_contrat (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_apprentissage_visite_lien_fk FOREIGN KEY (etablissement_id, confirmee_par_lien_id)
        REFERENCES public.ent_apprentissage_lien (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_apprentissage_visite_confirmee_chk CHECK ((confirmee_le IS NULL) = (confirmee_par_lien_id IS NULL)),
    CONSTRAINT ent_apprentissage_visite_realisee_chk CHECK ((etat = 'realisee') = (realisee_le IS NOT NULL))
);
CREATE INDEX IF NOT EXISTS ent_apprentissage_visite_contrat_idx ON public.ent_apprentissage_visite (etablissement_id, contrat_id, prevue_le);

-- ───────────────────────── 2. Livret (ajout seul : chaque saisie est une version) ─────────────────────────
CREATE TABLE IF NOT EXISTS public.ent_apprentissage_livret_ligne (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    contrat_id UUID NOT NULL,
    element_code TEXT NOT NULL CHECK (char_length(btrim(element_code)) BETWEEN 1 AND 40),
    element_libelle TEXT NOT NULL CHECK (char_length(btrim(element_libelle)) BETWEEN 1 AND 200),
    observe_le DATE NOT NULL,
    role TEXT NOT NULL CHECK (role IN ('maitre', 'formateur', 'apprenti')),
    -- Le maître d'apprentissage n'a pas de compte : il écrit par son lien ; formateur et apprenti par leur compte.
    auteur_user_id UUID,
    lien_id UUID,
    appreciation TEXT NOT NULL CHECK (char_length(btrim(appreciation)) BETWEEN 1 AND 2000),
    niveau SMALLINT CHECK (niveau IS NULL OR niveau BETWEEN 1 AND 4),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_apprentissage_livret_auteur_chk CHECK (
        (role = 'maitre' AND lien_id IS NOT NULL AND auteur_user_id IS NULL)
        OR (role <> 'maitre' AND lien_id IS NULL AND auteur_user_id IS NOT NULL)),
    CONSTRAINT ent_apprentissage_livret_contrat_fk FOREIGN KEY (etablissement_id, contrat_id)
        REFERENCES public.ent_apprentissage_contrat (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_apprentissage_livret_lien_fk FOREIGN KEY (etablissement_id, lien_id)
        REFERENCES public.ent_apprentissage_lien (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_apprentissage_livret_idx
    ON public.ent_apprentissage_livret_ligne (etablissement_id, contrat_id, element_code, role, cree_le DESC);

-- ───────────────────────── 3. Entretiens tripartites ─────────────────────────
CREATE TABLE IF NOT EXISTS public.ent_apprentissage_entretien (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    contrat_id UUID NOT NULL,
    tenu_le DATE NOT NULL,
    compte_rendu TEXT NOT NULL CHECK (char_length(btrim(compte_rendu)) BETWEEN 1 AND 4000),
    signe_apprenti_le TIMESTAMPTZ,
    signe_apprenti_user_id UUID,
    signe_maitre_le TIMESTAMPTZ,
    signe_maitre_lien_id UUID,
    signe_formateur_le TIMESTAMPTZ,
    signe_formateur_user_id UUID,
    cree_par_user_id UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_apprentissage_entretien_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_apprentissage_entretien_contrat_fk FOREIGN KEY (etablissement_id, contrat_id)
        REFERENCES public.ent_apprentissage_contrat (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_apprentissage_entretien_lien_fk FOREIGN KEY (etablissement_id, signe_maitre_lien_id)
        REFERENCES public.ent_apprentissage_lien (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_apprentissage_entretien_signatures_chk CHECK (
        (signe_apprenti_le IS NULL) = (signe_apprenti_user_id IS NULL)
        AND (signe_maitre_le IS NULL) = (signe_maitre_lien_id IS NULL)
        AND (signe_formateur_le IS NULL) = (signe_formateur_user_id IS NULL))
);
CREATE INDEX IF NOT EXISTS ent_apprentissage_entretien_idx ON public.ent_apprentissage_entretien (etablissement_id, contrat_id, tenu_le);

-- ───────────────────────── 4. Alertes (risque de rupture, difficulté) ─────────────────────────
CREATE TABLE IF NOT EXISTS public.ent_apprentissage_alerte (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    contrat_id UUID NOT NULL,
    a TIMESTAMPTZ NOT NULL DEFAULT now(),
    nature TEXT NOT NULL CHECK (nature IN ('risque_rupture', 'difficulte', 'autre')),
    description TEXT NOT NULL CHECK (char_length(btrim(description)) BETWEEN 1 AND 1000),
    signale_par_user_id UUID NOT NULL,
    traitee_le TIMESTAMPTZ,
    traitee_par_user_id UUID,
    traitement TEXT CHECK (traitement IS NULL OR char_length(btrim(traitement)) BETWEEN 1 AND 1000),
    CONSTRAINT ent_apprentissage_alerte_traitee_chk CHECK ((traitee_le IS NULL) = (traitee_par_user_id IS NULL AND traitement IS NULL)),
    CONSTRAINT ent_apprentissage_alerte_contrat_fk FOREIGN KEY (etablissement_id, contrat_id)
        REFERENCES public.ent_apprentissage_contrat (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_apprentissage_alerte_idx ON public.ent_apprentissage_alerte (etablissement_id, contrat_id, a);

-- ───────────────────────── 4 bis. Journal des liens : objets consultables élargis ─────────────────────────
-- Le maître d'apprentissage consulte aussi le livret, les visites et les entretiens (PBA9) ; chaque consultation reste journalisée.
ALTER TABLE public.ent_apprentissage_lien_acces DROP CONSTRAINT IF EXISTS ent_apprentissage_lien_acces_objet_consulte_check;
ALTER TABLE public.ent_apprentissage_lien_acces ADD CONSTRAINT ent_apprentissage_lien_acces_objet_consulte_check
    CHECK (objet_consulte IN ('contrat', 'calendrier', 'livret', 'visites', 'entretiens'));

-- ───────────────────────── 5. Gardes ─────────────────────────
CREATE OR REPLACE FUNCTION public.ent_trg_apprentissage_suivi_ajout_seul() RETURNS trigger AS $$
BEGIN
    RAISE EXCEPTION '% est en ajout seul (% interdit)', TG_TABLE_NAME, TG_OP;
END
$$ LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp;

DROP TRIGGER IF EXISTS ent_apprentissage_livret_ajout_seul ON public.ent_apprentissage_livret_ligne;
CREATE TRIGGER ent_apprentissage_livret_ajout_seul BEFORE UPDATE OR DELETE ON public.ent_apprentissage_livret_ligne
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_apprentissage_suivi_ajout_seul();
DROP TRIGGER IF EXISTS ent_apprentissage_livret_sans_truncate ON public.ent_apprentissage_livret_ligne;
CREATE TRIGGER ent_apprentissage_livret_sans_truncate BEFORE TRUNCATE ON public.ent_apprentissage_livret_ligne
    FOR EACH STATEMENT EXECUTE FUNCTION public.ent_trg_apprentissage_suivi_ajout_seul();

-- Un entretien est un brouillon jusqu'à ses trois signatures ; dès la première, le compte rendu est figé ; une signature
-- posée ne se retire ni ne se remplace ; un entretien ne se supprime pas une fois signé par quelqu'un.
CREATE OR REPLACE FUNCTION public.ent_trg_apprentissage_entretien_garde() RETURNS trigger AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        IF OLD.signe_apprenti_le IS NOT NULL OR OLD.signe_maitre_le IS NOT NULL OR OLD.signe_formateur_le IS NOT NULL THEN
            RAISE EXCEPTION 'un entretien déjà signé ne se supprime pas';
        END IF;
        RETURN OLD;
    END IF;
    IF NEW.contrat_id IS DISTINCT FROM OLD.contrat_id OR NEW.etablissement_id IS DISTINCT FROM OLD.etablissement_id THEN
        RAISE EXCEPTION 'entretien : le contrat ne se réécrit pas';
    END IF;
    IF (OLD.signe_apprenti_le IS NOT NULL AND (NEW.signe_apprenti_le IS DISTINCT FROM OLD.signe_apprenti_le OR NEW.signe_apprenti_user_id IS DISTINCT FROM OLD.signe_apprenti_user_id))
       OR (OLD.signe_maitre_le IS NOT NULL AND (NEW.signe_maitre_le IS DISTINCT FROM OLD.signe_maitre_le OR NEW.signe_maitre_lien_id IS DISTINCT FROM OLD.signe_maitre_lien_id))
       OR (OLD.signe_formateur_le IS NOT NULL AND (NEW.signe_formateur_le IS DISTINCT FROM OLD.signe_formateur_le OR NEW.signe_formateur_user_id IS DISTINCT FROM OLD.signe_formateur_user_id)) THEN
        RAISE EXCEPTION 'entretien : une signature posée ne se retire ni ne se remplace';
    END IF;
    IF (OLD.signe_apprenti_le IS NOT NULL OR OLD.signe_maitre_le IS NOT NULL OR OLD.signe_formateur_le IS NOT NULL)
       AND (NEW.compte_rendu IS DISTINCT FROM OLD.compte_rendu OR NEW.tenu_le IS DISTINCT FROM OLD.tenu_le) THEN
        RAISE EXCEPTION 'entretien : le compte rendu est figé dès la première signature';
    END IF;
    RETURN NEW;
END
$$ LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp;
DROP TRIGGER IF EXISTS ent_apprentissage_entretien_garde ON public.ent_apprentissage_entretien;
CREATE TRIGGER ent_apprentissage_entretien_garde BEFORE UPDATE OR DELETE ON public.ent_apprentissage_entretien
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_apprentissage_entretien_garde();

-- Une alerte ne se supprime pas ; seul son traitement se complète, une fois.
CREATE OR REPLACE FUNCTION public.ent_trg_apprentissage_alerte_garde() RETURNS trigger AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'une alerte d''apprentissage ne se supprime pas';
    END IF;
    IF NEW.id IS DISTINCT FROM OLD.id OR NEW.etablissement_id IS DISTINCT FROM OLD.etablissement_id OR NEW.contrat_id IS DISTINCT FROM OLD.contrat_id
       OR NEW.a IS DISTINCT FROM OLD.a OR NEW.nature IS DISTINCT FROM OLD.nature OR NEW.description IS DISTINCT FROM OLD.description
       OR NEW.signale_par_user_id IS DISTINCT FROM OLD.signale_par_user_id THEN
        RAISE EXCEPTION 'alerte : seule la clôture se renseigne';
    END IF;
    IF OLD.traitee_le IS NOT NULL THEN
        RAISE EXCEPTION 'alerte déjà traitée';
    END IF;
    RETURN NEW;
END
$$ LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp;
DROP TRIGGER IF EXISTS ent_apprentissage_alerte_garde ON public.ent_apprentissage_alerte;
CREATE TRIGGER ent_apprentissage_alerte_garde BEFORE UPDATE OR DELETE ON public.ent_apprentissage_alerte
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_apprentissage_alerte_garde();

-- Une visite ne se supprime pas ; son contrat et son formateur ne se réécrivent pas.
CREATE OR REPLACE FUNCTION public.ent_trg_apprentissage_visite_garde() RETURNS trigger AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'une visite ne se supprime pas : on l''annule';
    END IF;
    IF NEW.contrat_id IS DISTINCT FROM OLD.contrat_id OR NEW.etablissement_id IS DISTINCT FROM OLD.etablissement_id THEN
        RAISE EXCEPTION 'visite : le contrat ne se réécrit pas';
    END IF;
    IF OLD.etat IN ('realisee', 'annulee') AND (NEW.etat IS DISTINCT FROM OLD.etat OR NEW.compte_rendu IS DISTINCT FROM OLD.compte_rendu
       OR NEW.prevue_le IS DISTINCT FROM OLD.prevue_le) THEN
        RAISE EXCEPTION 'visite close : état, date et compte rendu figés';
    END IF;
    RETURN NEW;
END
$$ LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp;
DROP TRIGGER IF EXISTS ent_apprentissage_visite_garde ON public.ent_apprentissage_visite;
CREATE TRIGGER ent_apprentissage_visite_garde BEFORE UPDATE OR DELETE ON public.ent_apprentissage_visite
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_apprentissage_visite_garde();

SELECT ent_rls_poser(ARRAY['ent_apprentissage_visite', 'ent_apprentissage_livret_ligne', 'ent_apprentissage_entretien', 'ent_apprentissage_alerte']);
