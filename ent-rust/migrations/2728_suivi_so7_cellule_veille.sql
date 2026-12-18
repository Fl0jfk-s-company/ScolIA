-- 2728 — Socle 36, lot SO7 « cellule de veille et GPDS » (36_SUIVI_SOCIAL.md §10.7, §14.7 SOC-210 à SOC-220 ; R-SOC4). Niveau 1 : exige
-- l'attestation du DPO. **Tout est codé** : aucun texte libre, donc aucun contenu clinique ; les motifs sont une liste blanche
-- (aucun code de vigilance psychique, Q-SOC13).
--
-- * `ent_sui_veille_situation` : un élève suivi par la cellule, avec un motif codé non clinique. Ajout seul ; la clôture est une ligne
--   à part (`ent_sui_veille_cloture`, motif codé), une seule par situation.
-- * `ent_sui_veille_referent` : désignations successives du référent (la dernière fait foi).
-- * `ent_sui_veille_action` : action codée, responsable, échéance ; marquée faite une fois.
-- * `ent_sui_veille_reunion` et `_reunion_point` : séance (tenue une fois) et relevé de décisions codé par situation.
-- * `ent_sui_veille_famille` : information des titulaires de l'inscription ; leur opposition se pose une fois.
-- Aucun JSON, tableau ni BYTEA. Additive et rejouable. Règle 38 : fin de tableau.

CREATE TABLE IF NOT EXISTS public.ent_sui_veille_situation (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    eleve_id UUID NOT NULL,
    motif_code TEXT NOT NULL CHECK (motif_code IN ('assiduite', 'resultats', 'comportement', 'isolement_signale', 'situation_familiale', 'risque_decrochage', 'autre')),
    inscrit_par UUID NOT NULL,
    ouverte_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_sui_veille_situation_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_sui_veille_situation_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_sui_veille_situation_eleve_idx ON public.ent_sui_veille_situation (etablissement_id, eleve_id, ouverte_le);

CREATE TABLE IF NOT EXISTS public.ent_sui_veille_cloture (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    situation_id UUID NOT NULL,
    motif_cloture_code TEXT NOT NULL CHECK (motif_cloture_code IN ('objectifs_atteints', 'sortie_etablissement', 'orientation', 'autre')),
    close_par UUID NOT NULL,
    close_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_sui_veille_cloture_situation_uq UNIQUE (etablissement_id, situation_id),
    CONSTRAINT ent_sui_veille_cloture_situation_fk FOREIGN KEY (etablissement_id, situation_id)
        REFERENCES public.ent_sui_veille_situation (etablissement_id, id) ON DELETE RESTRICT
);

CREATE TABLE IF NOT EXISTS public.ent_sui_veille_referent (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    situation_id UUID NOT NULL,
    referent_user_id UUID NOT NULL,
    designe_par UUID NOT NULL,
    le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_sui_veille_referent_situation_fk FOREIGN KEY (etablissement_id, situation_id)
        REFERENCES public.ent_sui_veille_situation (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_sui_veille_referent_idx ON public.ent_sui_veille_referent (etablissement_id, situation_id, le);

CREATE TABLE IF NOT EXISTS public.ent_sui_veille_action (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    situation_id UUID NOT NULL,
    action_code TEXT NOT NULL CHECK (action_code IN ('tutorat', 'entretien_famille', 'orientation_psy', 'orientation_ass', 'amenagement_edt', 'ppre', 'stage_remobilisation', 'liaison_mlds_psad')),
    responsable_user_id UUID NOT NULL,
    echeance DATE NOT NULL,
    ajoutee_par UUID NOT NULL,
    ajoutee_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    faite_le TIMESTAMPTZ,
    CONSTRAINT ent_sui_veille_action_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_sui_veille_action_situation_fk FOREIGN KEY (etablissement_id, situation_id)
        REFERENCES public.ent_sui_veille_situation (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_sui_veille_action_idx ON public.ent_sui_veille_action (etablissement_id, situation_id, echeance);

CREATE TABLE IF NOT EXISTS public.ent_sui_veille_reunion (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    prevue_le DATE NOT NULL,
    cree_par UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    tenue_le TIMESTAMPTZ,
    CONSTRAINT ent_sui_veille_reunion_etab_id_uq UNIQUE (etablissement_id, id)
);

CREATE TABLE IF NOT EXISTS public.ent_sui_veille_reunion_point (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    reunion_id UUID NOT NULL,
    situation_id UUID NOT NULL,
    decision_code TEXT NOT NULL CHECK (decision_code IN ('maintenir', 'clore', 'ajouter_action', 'orienter', 'aucune')),
    inscrit_par UUID NOT NULL,
    le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_sui_veille_point_uq UNIQUE (etablissement_id, reunion_id, situation_id),
    CONSTRAINT ent_sui_veille_point_reunion_fk FOREIGN KEY (etablissement_id, reunion_id)
        REFERENCES public.ent_sui_veille_reunion (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_sui_veille_point_situation_fk FOREIGN KEY (etablissement_id, situation_id)
        REFERENCES public.ent_sui_veille_situation (etablissement_id, id) ON DELETE RESTRICT
);

CREATE TABLE IF NOT EXISTS public.ent_sui_veille_famille (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    situation_id UUID NOT NULL,
    titulaire_user_id UUID NOT NULL,
    informe_par UUID NOT NULL,
    informe_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    opposition_le TIMESTAMPTZ,
    CONSTRAINT ent_sui_veille_famille_uq UNIQUE (etablissement_id, situation_id, titulaire_user_id),
    CONSTRAINT ent_sui_veille_famille_situation_fk FOREIGN KEY (etablissement_id, situation_id)
        REFERENCES public.ent_sui_veille_situation (etablissement_id, id) ON DELETE RESTRICT
);

-- Ajout seul, sauf une colonne de fin posée une fois (action faite, réunion tenue, opposition d'un titulaire).
DO $$
DECLARE t TEXT;
BEGIN
    FOREACH t IN ARRAY ARRAY['ent_sui_veille_situation', 'ent_sui_veille_cloture', 'ent_sui_veille_referent', 'ent_sui_veille_reunion_point'] LOOP
        EXECUTE format('DROP TRIGGER IF EXISTS %I ON public.%I', t || '_ajout_seul', t);
        EXECUTE format('CREATE TRIGGER %I BEFORE UPDATE OR DELETE ON public.%I FOR EACH ROW EXECUTE FUNCTION public.ent_trg_ip_ajout_seul()', t || '_ajout_seul', t);
        EXECUTE format('DROP TRIGGER IF EXISTS %I ON public.%I', t || '_truncate', t);
        EXECUTE format('CREATE TRIGGER %I BEFORE TRUNCATE ON public.%I FOR EACH STATEMENT EXECUTE FUNCTION public.ent_trg_ip_ajout_seul()', t || '_truncate', t);
    END LOOP;
END $$;
DO $$
DECLARE r RECORD;
BEGIN
    FOR r IN SELECT * FROM (VALUES
        ('ent_sui_veille_action', 'faite_le'), ('ent_sui_veille_reunion', 'tenue_le'), ('ent_sui_veille_famille', 'opposition_le')) AS v(t, c) LOOP
        EXECUTE format('DROP TRIGGER IF EXISTS %I ON public.%I', r.t || '_fin_unique', r.t);
        EXECUTE format('CREATE TRIGGER %I BEFORE UPDATE OR DELETE ON public.%I FOR EACH ROW EXECUTE FUNCTION public.ent_trg_sui_so5_fin_unique(%L)', r.t || '_fin_unique', r.t, r.c);
        EXECUTE format('DROP TRIGGER IF EXISTS %I ON public.%I', r.t || '_truncate', r.t);
        EXECUTE format('CREATE TRIGGER %I BEFORE TRUNCATE ON public.%I FOR EACH STATEMENT EXECUTE FUNCTION public.ent_trg_sui_so5_fin_unique(%L)', r.t || '_truncate', r.t, r.c);
    END LOOP;
END $$;

SELECT ent_rls_poser(ARRAY['ent_sui_veille_situation', 'ent_sui_veille_cloture', 'ent_sui_veille_referent', 'ent_sui_veille_action',
                           'ent_sui_veille_reunion', 'ent_sui_veille_reunion_point', 'ent_sui_veille_famille']);
