-- 2986 — Socle 49 (paie), lot RH3a : types de compteurs, mouvements de compteurs (ajout seul), régime de temps de travail
-- (`docs/socles/49_PAIE.md` §25, RHP-143, RHP-150, RHP-154). Quantités en MILLIÈMES entiers (R-RH31 : décimal à 3 chiffres, jamais
-- de flottant). Un compteur ne se réécrit jamais : une erreur se corrige par un mouvement de correction motivé.
-- Aucune colonne JSON ni tableau (D-036). Additive et rejouable.

CREATE TABLE IF NOT EXISTS public.ent_rh_compteur_type (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    code TEXT NOT NULL CHECK (code IN ('cp', 'repos', 'heures_annualisees', 'cet')),
    libelle TEXT NOT NULL CHECK (char_length(btrim(libelle)) BETWEEN 1 AND 80),
    unite TEXT NOT NULL CHECK (unite IN ('jours', 'heures')),
    cree_par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_rh_compteur_type_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_rh_compteur_type_code_uq UNIQUE (etablissement_id, code)
);

CREATE TABLE IF NOT EXISTS public.ent_rh_compteur_mvt (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    salarie_id UUID NOT NULL,
    type_id UUID NOT NULL,
    date_mvt DATE NOT NULL,
    quantite_milli BIGINT NOT NULL CHECK (quantite_milli <> 0 AND abs(quantite_milli) <= 1000000000),
    origine TEXT NOT NULL CHECK (origine IN ('acquisition', 'prise', 'correction', 'recalage_paie', 'reprise')),
    source_id UUID,
    motif TEXT CHECK (motif IS NULL OR char_length(btrim(motif)) BETWEEN 3 AND 200),
    par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_rh_compteur_mvt_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_rh_compteur_mvt_salarie_fk FOREIGN KEY (etablissement_id, salarie_id)
        REFERENCES public.ent_rh_salarie (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_rh_compteur_mvt_type_fk FOREIGN KEY (etablissement_id, type_id)
        REFERENCES public.ent_rh_compteur_type (etablissement_id, id) ON DELETE RESTRICT,
    -- Signe cohérent avec l'origine ; une correction ou un recalage est toujours motivé.
    CONSTRAINT ent_rh_compteur_mvt_signe_chk CHECK (
        (origine = 'acquisition' AND quantite_milli > 0) OR (origine = 'prise' AND quantite_milli < 0)
        OR origine IN ('correction', 'recalage_paie', 'reprise')),
    CONSTRAINT ent_rh_compteur_mvt_motif_chk CHECK (origine NOT IN ('correction', 'recalage_paie') OR motif IS NOT NULL)
);
CREATE INDEX IF NOT EXISTS ent_rh_compteur_mvt_salarie_idx ON public.ent_rh_compteur_mvt (etablissement_id, salarie_id, type_id, date_mvt);

DROP TRIGGER IF EXISTS ent_rh_compteur_mvt_ajout_seul ON public.ent_rh_compteur_mvt;
CREATE TRIGGER ent_rh_compteur_mvt_ajout_seul BEFORE UPDATE OR DELETE ON public.ent_rh_compteur_mvt
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_rh_journal_ajout_seul();
DROP TRIGGER IF EXISTS ent_rh_compteur_mvt_sans_truncate ON public.ent_rh_compteur_mvt;
CREATE TRIGGER ent_rh_compteur_mvt_sans_truncate BEFORE TRUNCATE ON public.ent_rh_compteur_mvt
    FOR EACH STATEMENT EXECUTE FUNCTION public.ent_trg_rh_journal_ajout_seul();

-- Régime de temps de travail d'un contrat : durée annualisée ou non, par période sans chevauchement.
CREATE TABLE IF NOT EXISTS public.ent_rh_regime_temps (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    contrat_id UUID NOT NULL,
    du DATE NOT NULL,
    au DATE,
    annualise BOOLEAN NOT NULL,
    heures_annuelles_milli BIGINT CHECK (heures_annuelles_milli IS NULL OR heures_annuelles_milli BETWEEN 1000 AND 3000000),
    decide_par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    decide_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_rh_regime_temps_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_rh_regime_temps_contrat_fk FOREIGN KEY (etablissement_id, contrat_id)
        REFERENCES public.ent_rh_contrat (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_rh_regime_temps_dates_chk CHECK (au IS NULL OR au >= du),
    CONSTRAINT ent_rh_regime_temps_annualise_chk CHECK (annualise = (heures_annuelles_milli IS NOT NULL))
);
DO $$ BEGIN
    ALTER TABLE public.ent_rh_regime_temps ADD CONSTRAINT ent_rh_regime_temps_pas_de_chevauchement
        EXCLUDE USING gist (etablissement_id WITH =, contrat_id WITH =, daterange(du, au, '[]') WITH &&);
EXCEPTION WHEN duplicate_object OR duplicate_table THEN NULL; END $$;

ALTER TABLE public.ent_rh_journal DROP CONSTRAINT IF EXISTS ent_rh_journal_action_check;
ALTER TABLE public.ent_rh_journal ADD CONSTRAINT ent_rh_journal_action_check CHECK (action IN (
    'employeur_declare', 'salarie_enrole', 'nir_lu', 'iban_lu', 'iban_demande', 'iban_valide', 'iban_refuse',
    'pieces_parametrees', 'piece_deposee', 'piece_retiree', 'dossier_lu',
    'contrat_prepare', 'contrat_signe', 'contrat_annule', 'avenant_prepare', 'avenant_signe', 'remuneration_fixee',
    'remuneration_lue', 'essai_renouvele', 'contrat_termine', 'contrat_rompu', 'terme_modifie', 'fin_annoncee',
    'compteur_declare', 'compteur_mouvement', 'regime_defini'));

SELECT ent_rls_poser(ARRAY['ent_rh_compteur_type', 'ent_rh_compteur_mvt', 'ent_rh_regime_temps']);
