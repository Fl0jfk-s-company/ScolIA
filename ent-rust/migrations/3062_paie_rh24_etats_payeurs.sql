-- 3062 — Socle 49 (paie), lot RH24 : états mensuels vers les payeurs externes (`docs/socles/49_PAIE.md` §36.5, §36.10 ;
-- RHP-343 à 349, 365, 366). ScolIA ne construit pas de paie de droit public : il remet au payeur (rectorat, DSDEN, EPLE
-- mutualisateur, collectivité, DGFiP) un ÉTAT MENSUEL du service fait et des absences, contrôlé, arrêté et signé par la direction,
-- remis dans le format du payeur, avec accusé et alerte de retard (R-RH86).
-- Les lignes sont typées : AUCUNE nature médicale (la nature codée du socle 15 est réduite à une catégorie non sensible).
-- Aucune colonne JSON ni tableau (D-036). Additive et rejouable.

CREATE TABLE IF NOT EXISTS public.ent_rh_payeur_externe (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    libelle TEXT NOT NULL CHECK (char_length(btrim(libelle)) BETWEEN 1 AND 120),
    nature TEXT NOT NULL CHECK (nature IN ('etat_rectorat', 'etat_dsden', 'eple_mutualisateur', 'dgfip_paye_a_facon', 'collectivite')),
    -- Organisme du socle 4 : sans clé étrangère tant que la table n'existe pas.
    organisme_id UUID,
    format TEXT NOT NULL CHECK (format IN ('fichier', 'pdf_signe', 'demarche_en_ligne')),
    jour_limite SMALLINT NOT NULL CHECK (jour_limite BETWEEN 1 AND 28),
    actif BOOLEAN NOT NULL DEFAULT true,
    cree_par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_rh_payeur_externe_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_rh_payeur_externe_libelle_uq UNIQUE (etablissement_id, libelle)
);

CREATE TABLE IF NOT EXISTS public.ent_rh_etat_payeur (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    payeur_id UUID NOT NULL,
    -- Premier jour du mois couvert.
    mois DATE NOT NULL CHECK (mois = date_trunc('month', mois)::date),
    -- 0 = état d'origine ; > 0 = état rectificatif (RHP-348), lié à l'état qu'il rectifie.
    rang INT NOT NULL DEFAULT 0 CHECK (rang BETWEEN 0 AND 20),
    rectifie_id UUID,
    etat TEXT NOT NULL DEFAULT 'prepare' CHECK (etat IN ('prepare', 'controle', 'arrete', 'remis', 'accuse')),
    prepare_par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    prepare_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    arrete_par_user_id UUID REFERENCES public.ent_user (id),
    arrete_le TIMESTAMPTZ,
    -- Empreinte SHA-256 (hex) du contenu arrêté : preuve que l'état remis est celui qui a été signé.
    empreinte TEXT CHECK (empreinte IS NULL OR empreinte ~ '^[0-9a-f]{64}$'),
    objet_id UUID,
    remis_le TIMESTAMPTZ,
    remis_par_user_id UUID REFERENCES public.ent_user (id),
    accuse_le TIMESTAMPTZ,
    accuse_ref TEXT CHECK (accuse_ref IS NULL OR char_length(btrim(accuse_ref)) BETWEEN 1 AND 80),
    CONSTRAINT ent_rh_etat_payeur_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_rh_etat_payeur_rang_uq UNIQUE (etablissement_id, payeur_id, mois, rang),
    CONSTRAINT ent_rh_etat_payeur_payeur_fk FOREIGN KEY (etablissement_id, payeur_id)
        REFERENCES public.ent_rh_payeur_externe (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_rh_etat_payeur_rectifie_fk FOREIGN KEY (etablissement_id, rectifie_id)
        REFERENCES public.ent_rh_etat_payeur (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_rh_etat_payeur_rectifie_chk CHECK ((rang = 0) = (rectifie_id IS NULL)),
    CONSTRAINT ent_rh_etat_payeur_arrete_chk CHECK (
        (etat IN ('prepare', 'controle')) = (arrete_par_user_id IS NULL AND arrete_le IS NULL AND empreinte IS NULL)),
    CONSTRAINT ent_rh_etat_payeur_remis_chk CHECK ((etat IN ('remis', 'accuse')) = (remis_le IS NOT NULL)),
    CONSTRAINT ent_rh_etat_payeur_accuse_chk CHECK ((etat = 'accuse') = (accuse_le IS NOT NULL))
);

CREATE TABLE IF NOT EXISTS public.ent_rh_etat_payeur_ligne (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    etat_id UUID NOT NULL,
    engagement_id UUID NOT NULL,
    -- Catégorie NON médicale : une absence pour raison de santé est toujours remontée comme `absence` (R-RH6).
    nature_code TEXT NOT NULL CHECK (nature_code IN (
        'service_fait', 'absence', 'conge_paye', 'greve', 'autorisation_absence', 'formation', 'hse', 'suppleance')),
    du DATE NOT NULL,
    au DATE NOT NULL,
    heures_centiemes BIGINT CHECK (heures_centiemes IS NULL OR heures_centiemes BETWEEN 0 AND 74400),
    quantite BIGINT CHECK (quantite IS NULL OR quantite BETWEEN 0 AND 1000000),
    origine TEXT NOT NULL CHECK (origine IN ('absence_socle15', 'saisie')),
    source_id UUID,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_rh_etat_payeur_ligne_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_rh_etat_payeur_ligne_dates_chk CHECK (au >= du),
    CONSTRAINT ent_rh_etat_payeur_ligne_etat_fk FOREIGN KEY (etablissement_id, etat_id)
        REFERENCES public.ent_rh_etat_payeur (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_rh_etat_payeur_ligne_engagement_fk FOREIGN KEY (etablissement_id, engagement_id)
        REFERENCES public.ent_agent_engagement (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_rh_etat_payeur_ligne_idx ON public.ent_rh_etat_payeur_ligne (etablissement_id, etat_id, engagement_id);
CREATE UNIQUE INDEX IF NOT EXISTS ent_rh_etat_payeur_ligne_source_uq
    ON public.ent_rh_etat_payeur_ligne (etablissement_id, etat_id, source_id) WHERE source_id IS NOT NULL;

-- Contestation d'une ligne par l'agent concerné, avant l'arrêté (RHP-365, CRH-107) ; traitée par la gestion.
CREATE TABLE IF NOT EXISTS public.ent_rh_etat_contestation (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    etat_id UUID NOT NULL,
    ligne_id UUID,
    par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    objet TEXT NOT NULL CHECK (char_length(btrim(objet)) BETWEEN 3 AND 300),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    traitee_par_user_id UUID REFERENCES public.ent_user (id),
    traitee_le TIMESTAMPTZ,
    reponse TEXT CHECK (reponse IS NULL OR char_length(btrim(reponse)) BETWEEN 3 AND 300),
    CONSTRAINT ent_rh_etat_contestation_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_rh_etat_contestation_etat_fk FOREIGN KEY (etablissement_id, etat_id)
        REFERENCES public.ent_rh_etat_payeur (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_rh_etat_contestation_ligne_fk FOREIGN KEY (etablissement_id, ligne_id)
        REFERENCES public.ent_rh_etat_payeur_ligne (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_rh_etat_contestation_traitee_chk CHECK (
        (traitee_le IS NULL) = (traitee_par_user_id IS NULL AND reponse IS NULL))
);

-- Immuabilité : un état arrêté ne change plus (ni ses lignes) ; seuls l'avancement de la remise et de l'accusé sont permis.
CREATE OR REPLACE FUNCTION public.ent_trg_rh_etat_payeur_immuable() RETURNS trigger AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'un état payeur ne se supprime pas' USING ERRCODE = '23514';
    END IF;
    IF OLD.etat IN ('arrete', 'remis', 'accuse') AND (
        NEW.payeur_id IS DISTINCT FROM OLD.payeur_id OR NEW.mois IS DISTINCT FROM OLD.mois OR NEW.rang IS DISTINCT FROM OLD.rang
        OR NEW.rectifie_id IS DISTINCT FROM OLD.rectifie_id OR NEW.arrete_par_user_id IS DISTINCT FROM OLD.arrete_par_user_id
        OR NEW.arrete_le IS DISTINCT FROM OLD.arrete_le OR NEW.empreinte IS DISTINCT FROM OLD.empreinte
        OR NEW.prepare_par_user_id IS DISTINCT FROM OLD.prepare_par_user_id
        OR (OLD.remis_le IS NOT NULL AND (NEW.remis_le IS DISTINCT FROM OLD.remis_le OR NEW.remis_par_user_id IS DISTINCT FROM OLD.remis_par_user_id))
        OR (OLD.accuse_le IS NOT NULL AND (NEW.accuse_le IS DISTINCT FROM OLD.accuse_le OR NEW.accuse_ref IS DISTINCT FROM OLD.accuse_ref))
        OR (OLD.etat = 'accuse' AND NEW.etat IS DISTINCT FROM OLD.etat)
        OR (OLD.etat = 'remis' AND NEW.etat NOT IN ('remis', 'accuse'))
        OR (OLD.etat = 'arrete' AND NEW.etat NOT IN ('arrete', 'remis'))) THEN
        RAISE EXCEPTION 'un état arrêté est immuable : on le rectifie par un état rectificatif' USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END $$ LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp;
DROP TRIGGER IF EXISTS ent_rh_etat_payeur_immuable ON public.ent_rh_etat_payeur;
CREATE TRIGGER ent_rh_etat_payeur_immuable BEFORE UPDATE OR DELETE ON public.ent_rh_etat_payeur
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_rh_etat_payeur_immuable();

CREATE OR REPLACE FUNCTION public.ent_trg_rh_etat_payeur_ligne_gel() RETURNS trigger AS $$
DECLARE
    v_etat TEXT;
    v_id UUID;
BEGIN
    v_id := CASE WHEN TG_OP = 'INSERT' THEN NEW.etat_id ELSE OLD.etat_id END;
    SELECT etat INTO v_etat FROM public.ent_rh_etat_payeur WHERE id = v_id;
    IF v_etat IN ('arrete', 'remis', 'accuse') THEN
        RAISE EXCEPTION 'les lignes d''un état arrêté sont gelées' USING ERRCODE = '23514';
    END IF;
    RETURN CASE WHEN TG_OP = 'DELETE' THEN OLD ELSE NEW END;
END $$ LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp;
DROP TRIGGER IF EXISTS ent_rh_etat_payeur_ligne_gel ON public.ent_rh_etat_payeur_ligne;
CREATE TRIGGER ent_rh_etat_payeur_ligne_gel BEFORE INSERT OR UPDATE OR DELETE ON public.ent_rh_etat_payeur_ligne
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_rh_etat_payeur_ligne_gel();

SELECT ent_rls_poser(ARRAY['ent_rh_payeur_externe', 'ent_rh_etat_payeur', 'ent_rh_etat_payeur_ligne', 'ent_rh_etat_contestation']);
