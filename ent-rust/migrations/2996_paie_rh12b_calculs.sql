-- 2996 — Socle 49 (paie), lot RH12b : profils de cotisation, calculs de la paie, bulletins (`docs/socles/49_PAIE.md` §34.3, §34.13 ;
-- RHP-283 à RHP-288 ; R-RH51).
--
-- * `ent_paie_profil` : profil de cotisation d'un contrat, daté (population, classification EPNL, prévoyance, complémentaire santé).
--   Le salarié hérite de son profil par son contrat (§34.3 point 4) : aucune case libre sur le bulletin.
-- * `ent_paie_calcul` : un calcul de la paie du mois pour un employeur ; au plus un calcul vivant (calculé ou validé) par mois.
--   Il se valide par une AUTRE personne que celle qui l'a lancé ; un calcul validé ne s'annule pas (on régularise le mois suivant, R-RH60).
-- * `ent_paie_bulletin` (+ lignes, variables, références) : ce qu'il faut pour REJOUER un bulletin à l'identique (R-RH51) : les entrées
--   (colonnes et lignes typées, aucun JSON), la version de chaque valeur de référentiel lue, les lignes calculées, l'empreinte SHA-256.
--   Ajout seul : aucun bulletin, aucune ligne ne se modifie ni ne se supprime.
-- * `ent_paie_cumul` : cumuls de l'année par salarié, mis à jour à la validation seulement.
-- Montants en centimes, taux en millionièmes, heures en centièmes : entiers seulement. Additive et rejouable.

CREATE TABLE IF NOT EXISTS public.ent_paie_profil (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    contrat_id UUID NOT NULL,
    du DATE NOT NULL,
    au DATE,
    population TEXT NOT NULL CHECK (population IN ('non_cadre', 'cadre', 'apprenti', 'stagiaire')),
    classification TEXT CHECK (classification IS NULL OR classification ~ '^[a-z0-9][a-z0-9_.-]{0,59}$'),
    couvert_prevoyance BOOLEAN NOT NULL,
    couvert_mutuelle BOOLEAN NOT NULL,
    decide_par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    decide_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_paie_profil_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_paie_profil_contrat_fk FOREIGN KEY (etablissement_id, contrat_id)
        REFERENCES public.ent_rh_contrat (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_paie_profil_dates_chk CHECK (au IS NULL OR au >= du)
);
DO $$ BEGIN
    ALTER TABLE public.ent_paie_profil ADD CONSTRAINT ent_paie_profil_pas_de_chevauchement
        EXCLUDE USING gist (etablissement_id WITH =, contrat_id WITH =, daterange(du, au, '[]') WITH &&);
EXCEPTION WHEN duplicate_object OR duplicate_table THEN NULL; END $$;

CREATE TABLE IF NOT EXISTS public.ent_paie_calcul (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    employeur_id UUID NOT NULL,
    annee INT NOT NULL CHECK (annee BETWEEN 2000 AND 2200),
    mois INT NOT NULL CHECK (mois BETWEEN 1 AND 12),
    etat TEXT NOT NULL DEFAULT 'calcule' CHECK (etat IN ('calcule', 'valide', 'annule')),
    lance_par UUID NOT NULL REFERENCES public.ent_user (id),
    lance_le TIMESTAMPTZ NOT NULL,
    valide_par UUID REFERENCES public.ent_user (id),
    valide_le TIMESTAMPTZ,
    annule_par UUID REFERENCES public.ent_user (id),
    annule_le TIMESTAMPTZ,
    annule_motif TEXT CHECK (annule_motif IS NULL OR char_length(btrim(annule_motif)) BETWEEN 5 AND 300),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_paie_calcul_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_paie_calcul_employeur_fk FOREIGN KEY (etablissement_id, employeur_id)
        REFERENCES public.ent_rh_employeur (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_paie_calcul_validation_chk CHECK (
        (etat = 'valide') = (valide_par IS NOT NULL AND valide_le IS NOT NULL)),
    -- Quatre yeux : celle ou celui qui lance le calcul ne le valide pas.
    CONSTRAINT ent_paie_calcul_deux_personnes_chk CHECK (valide_par IS NULL OR valide_par <> lance_par),
    CONSTRAINT ent_paie_calcul_annulation_chk CHECK (
        (etat = 'annule') = (annule_par IS NOT NULL AND annule_le IS NOT NULL AND annule_motif IS NOT NULL)
        AND (etat <> 'annule' OR valide_par IS NULL))
);
CREATE UNIQUE INDEX IF NOT EXISTS ent_paie_calcul_un_vivant_uq
    ON public.ent_paie_calcul (etablissement_id, employeur_id, annee, mois) WHERE etat IN ('calcule', 'valide');

CREATE TABLE IF NOT EXISTS public.ent_paie_bulletin (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    calcul_id UUID NOT NULL,
    salarie_id UUID NOT NULL,
    contrat_id UUID NOT NULL,
    numero TEXT NOT NULL CHECK (numero ~ '^[0-9]{6}-[A-Za-z0-9._-]{1,30}$'),
    -- Entrées du calcul (variables arrêtées, contrat et rémunération à date).
    population TEXT NOT NULL CHECK (population IN ('non_cadre', 'cadre', 'apprenti', 'stagiaire')),
    cdd BOOLEAN NOT NULL,
    contrat_heures_centiemes BIGINT NOT NULL CHECK (contrat_heures_centiemes BETWEEN 1 AND 30000),
    salaire_base_centimes BIGINT NOT NULL CHECK (salaire_base_centimes BETWEEN 0 AND 10000000000),
    prorata_presence_pm BIGINT NOT NULL CHECK (prorata_presence_pm BETWEEN 1 AND 1000000),
    prorata_plafond_pm BIGINT NOT NULL CHECK (prorata_plafond_pm BETWEEN 1 AND 1000000),
    anciennete_annees INT NOT NULL CHECK (anciennete_annees BETWEEN 0 AND 80),
    classification TEXT,
    maintien_centimes BIGINT NOT NULL CHECK (maintien_centimes >= 0),
    avantages_nature_centimes BIGINT NOT NULL CHECK (avantages_nature_centimes >= 0),
    indemnites_non_soumises_centimes BIGINT NOT NULL CHECK (indemnites_non_soumises_centimes >= 0),
    acomptes_centimes BIGINT NOT NULL CHECK (acomptes_centimes >= 0),
    saisies_centimes BIGINT NOT NULL CHECK (saisies_centimes >= 0),
    couvert_prevoyance BOOLEAN NOT NULL,
    couvert_mutuelle BOOLEAN NOT NULL,
    taux_pas_pm BIGINT CHECK (taux_pas_pm IS NULL OR taux_pas_pm BETWEEN 0 AND 500000),
    -- Résultats.
    brut_centimes BIGINT NOT NULL,
    non_soumis_centimes BIGINT NOT NULL,
    assiette_plafonnee_centimes BIGINT NOT NULL,
    total_cotisations_sal_centimes BIGINT NOT NULL,
    total_cotisations_pat_centimes BIGINT NOT NULL,
    csg_crds_assiette_centimes BIGINT NOT NULL,
    net_social_centimes BIGINT NOT NULL,
    net_imposable_centimes BIGINT NOT NULL,
    pas_base_centimes BIGINT NOT NULL,
    pas_taux_pm BIGINT NOT NULL,
    pas_centimes BIGINT NOT NULL,
    net_avant_pas_centimes BIGINT NOT NULL,
    net_a_payer_centimes BIGINT NOT NULL,
    cout_employeur_centimes BIGINT NOT NULL,
    heures_remunerees_centiemes BIGINT NOT NULL,
    anomalies_bloquantes INT NOT NULL CHECK (anomalies_bloquantes >= 0),
    anomalies_avertissements INT NOT NULL CHECK (anomalies_avertissements >= 0),
    empreinte TEXT NOT NULL CHECK (empreinte ~ '^[0-9a-f]{64}$'),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_paie_bulletin_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_paie_bulletin_un_par_calcul_uq UNIQUE (etablissement_id, calcul_id, salarie_id),
    CONSTRAINT ent_paie_bulletin_numero_uq UNIQUE (etablissement_id, calcul_id, numero),
    CONSTRAINT ent_paie_bulletin_calcul_fk FOREIGN KEY (etablissement_id, calcul_id)
        REFERENCES public.ent_paie_calcul (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_paie_bulletin_salarie_fk FOREIGN KEY (etablissement_id, salarie_id)
        REFERENCES public.ent_rh_salarie (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_paie_bulletin_contrat_fk FOREIGN KEY (etablissement_id, contrat_id)
        REFERENCES public.ent_rh_contrat (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_paie_bulletin_salarie_idx ON public.ent_paie_bulletin (etablissement_id, salarie_id);

CREATE TABLE IF NOT EXISTS public.ent_paie_bulletin_ligne (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    bulletin_id UUID NOT NULL,
    ordre BIGINT NOT NULL,
    rubrique TEXT NOT NULL CHECK (rubrique ~ '^[a-z][a-z0-9_]{2,59}$'),
    nature TEXT NOT NULL CHECK (nature IN ('gain', 'cotisation', 'reduction', 'non_soumis', 'retenue')),
    base_centimes BIGINT NOT NULL,
    taux_sal_pm BIGINT,
    taux_pat_pm BIGINT,
    montant_sal_centimes BIGINT NOT NULL,
    montant_pat_centimes BIGINT NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_paie_bulletin_ligne_uq UNIQUE (etablissement_id, bulletin_id, ordre, rubrique),
    CONSTRAINT ent_paie_bulletin_ligne_bulletin_fk FOREIGN KEY (etablissement_id, bulletin_id)
        REFERENCES public.ent_paie_bulletin (etablissement_id, id) ON DELETE RESTRICT
);

-- Entrées en lignes typées (jamais de JSON) : absence (code = nature, valeur = heures), heures_sup et heures_compl (valeur = heures,
-- valeur2 = majoration), prime (code, valeur = montant, valeur2 = 1 si soumise), cumul_avant (code = cumul, valeur = montant).
CREATE TABLE IF NOT EXISTS public.ent_paie_bulletin_variable (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    bulletin_id UUID NOT NULL,
    genre TEXT NOT NULL CHECK (genre IN ('absence', 'heures_sup', 'heures_compl', 'prime', 'cumul_avant')),
    rang INT NOT NULL CHECK (rang >= 0),
    code TEXT NOT NULL CHECK (code = '' OR code ~ '^[a-z][a-z0-9_]{2,59}$'),
    valeur BIGINT NOT NULL,
    valeur2 BIGINT,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_paie_bulletin_variable_uq UNIQUE (etablissement_id, bulletin_id, genre, rang),
    CONSTRAINT ent_paie_bulletin_variable_bulletin_fk FOREIGN KEY (etablissement_id, bulletin_id)
        REFERENCES public.ent_paie_bulletin (etablissement_id, id) ON DELETE RESTRICT
);

-- Version de chaque valeur de référentiel lue : de quoi rejouer le bulletin dix ans plus tard, même si le référentiel a évolué.
CREATE TABLE IF NOT EXISTS public.ent_paie_bulletin_reference (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    bulletin_id UUID NOT NULL,
    code TEXT NOT NULL CHECK (code ~ '^[a-z][a-z0-9_]{2,59}$'),
    cle TEXT NOT NULL DEFAULT '' CHECK (cle = '' OR cle ~ '^[a-z0-9][a-z0-9_.-]{0,59}$'),
    valeur BIGINT NOT NULL,
    version_id TEXT NOT NULL CHECK (char_length(version_id) BETWEEN 1 AND 64),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_paie_bulletin_reference_uq UNIQUE (etablissement_id, bulletin_id, code, cle),
    CONSTRAINT ent_paie_bulletin_reference_bulletin_fk FOREIGN KEY (etablissement_id, bulletin_id)
        REFERENCES public.ent_paie_bulletin (etablissement_id, id) ON DELETE RESTRICT
);

CREATE TABLE IF NOT EXISTS public.ent_paie_cumul (
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    salarie_id UUID NOT NULL,
    annee INT NOT NULL CHECK (annee BETWEEN 2000 AND 2200),
    code TEXT NOT NULL CHECK (code ~ '^[a-z][a-z0-9_]{2,59}$'),
    montant_centimes BIGINT NOT NULL,
    maj_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (etablissement_id, salarie_id, annee, code),
    CONSTRAINT ent_paie_cumul_salarie_fk FOREIGN KEY (etablissement_id, salarie_id)
        REFERENCES public.ent_rh_salarie (etablissement_id, id) ON DELETE RESTRICT
);

-- Ajout seul : un bulletin, ses lignes, ses entrées et ses références ne se modifient ni ne se suppriment (TRUNCATE compris).
DO $$
DECLARE t TEXT;
BEGIN
    FOREACH t IN ARRAY ARRAY['ent_paie_bulletin', 'ent_paie_bulletin_ligne', 'ent_paie_bulletin_variable', 'ent_paie_bulletin_reference']
    LOOP
        EXECUTE format('DROP TRIGGER IF EXISTS %I ON public.%I', t || '_ajout_seul', t);
        EXECUTE format('CREATE TRIGGER %I BEFORE UPDATE OR DELETE ON public.%I FOR EACH ROW EXECUTE FUNCTION public.ent_trg_rh_journal_ajout_seul()',
                       t || '_ajout_seul', t);
        EXECUTE format('DROP TRIGGER IF EXISTS %I ON public.%I', t || '_sans_truncate', t);
        EXECUTE format('CREATE TRIGGER %I BEFORE TRUNCATE ON public.%I FOR EACH STATEMENT EXECUTE FUNCTION public.ent_trg_rh_journal_ajout_seul()',
                       t || '_sans_truncate', t);
    END LOOP;
END $$;

-- Calcul : seules transitions permises, calculé → validé et calculé → annulé ; l'identité du calcul ne change jamais ; jamais supprimé.
CREATE OR REPLACE FUNCTION public.ent_trg_paie_calcul_garde() RETURNS trigger
    LANGUAGE plpgsql
    SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP = 'TRUNCATE' OR TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'calcul de paie : suppression interdite' USING ERRCODE = '23514';
    END IF;
    IF NEW.id IS DISTINCT FROM OLD.id OR NEW.etablissement_id IS DISTINCT FROM OLD.etablissement_id
       OR NEW.employeur_id IS DISTINCT FROM OLD.employeur_id OR NEW.annee IS DISTINCT FROM OLD.annee
       OR NEW.mois IS DISTINCT FROM OLD.mois OR NEW.lance_par IS DISTINCT FROM OLD.lance_par
       OR NEW.lance_le IS DISTINCT FROM OLD.lance_le THEN
        RAISE EXCEPTION 'calcul de paie : l''identité d''un calcul ne change pas' USING ERRCODE = '23514';
    END IF;
    IF OLD.etat <> 'calcule' THEN
        RAISE EXCEPTION 'calcul de paie : un calcul validé ou annulé ne change plus' USING ERRCODE = '23514';
    END IF;
    IF NEW.etat NOT IN ('valide', 'annule') THEN
        RAISE EXCEPTION 'calcul de paie : transition interdite' USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END $$;
DROP TRIGGER IF EXISTS ent_paie_calcul_garde ON public.ent_paie_calcul;
CREATE TRIGGER ent_paie_calcul_garde BEFORE UPDATE OR DELETE ON public.ent_paie_calcul
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_paie_calcul_garde();
DROP TRIGGER IF EXISTS ent_paie_calcul_sans_truncate ON public.ent_paie_calcul;
CREATE TRIGGER ent_paie_calcul_sans_truncate BEFORE TRUNCATE ON public.ent_paie_calcul
    FOR EACH STATEMENT EXECUTE FUNCTION public.ent_trg_paie_calcul_garde();

SELECT ent_rls_poser(ARRAY['ent_paie_profil', 'ent_paie_calcul', 'ent_paie_bulletin', 'ent_paie_bulletin_ligne',
                           'ent_paie_bulletin_variable', 'ent_paie_bulletin_reference', 'ent_paie_cumul']);
