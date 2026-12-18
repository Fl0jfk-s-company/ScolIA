-- 2726 — Socle 36, lot SO5 « psychologue, coordination » (36_SUIVI_SOCIAL.md §14.5 SOC-170 à SOC-175 ; R-SOC6, R-SOC17, R-SOC18 ;
-- DSOC-02, DSOC-03, DSOC-12). Niveau 1 : aucune note clinique (elle relève du cabinet, niveau 2).
--
-- * `ent_sui_entretien` : un entretien tenu (jour, durée, nature neutre), sans note. Ajout seul.
-- * `ent_sui_suivi` : un suivi ouvert, puis clos (une fois). Un seul suivi vivant par élève et par cercle.
-- * `ent_sui_consentement` : accord d'un titulaire (bilan, suivi), retiré une fois au plus.
-- * `ent_sui_opposition_eleve` : l'élève s'oppose à une communication à ses parents (SOC-175), levée une fois au plus.
-- * `ent_sui_communication` : message du professionnel à un titulaire, dans l'ENT, texte scellé, ajout seul (aucun courriel).
-- * `ent_sui_acces_majeur` : l'élève majeur ouvre, puis révoque, l'accès d'un titulaire (sans cela, les parents d'un majeur n'ont rien).
-- Aucun JSON, tableau ni BYTEA. Additive et rejouable. Règle 38 : fin de tableau.

CREATE TABLE IF NOT EXISTS public.ent_sui_entretien (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    eleve_id UUID NOT NULL,
    cercle TEXT NOT NULL CHECK (cercle IN ('psy', 'social')),
    professionnel_user_id UUID NOT NULL,
    le DATE NOT NULL,
    duree_minutes INTEGER NOT NULL CHECK (duree_minutes BETWEEN 5 AND 480),
    nature TEXT NOT NULL CHECK (nature IN ('individuel', 'famille', 'orientation', 'urgence', 'partenaire')),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_sui_entretien_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_sui_entretien_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_sui_entretien_pro_idx ON public.ent_sui_entretien (etablissement_id, professionnel_user_id, le);
CREATE INDEX IF NOT EXISTS ent_sui_entretien_eleve_idx ON public.ent_sui_entretien (etablissement_id, eleve_id, le);

CREATE TABLE IF NOT EXISTS public.ent_sui_suivi (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    eleve_id UUID NOT NULL,
    cercle TEXT NOT NULL CHECK (cercle IN ('psy', 'social')),
    professionnel_user_id UUID NOT NULL,
    ouvert_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    clos_le TIMESTAMPTZ,
    eleve_accepte_pastille BOOLEAN NOT NULL DEFAULT false,
    CONSTRAINT ent_sui_suivi_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_sui_suivi_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id) ON DELETE RESTRICT
);
CREATE UNIQUE INDEX IF NOT EXISTS ent_sui_suivi_vivant_uq ON public.ent_sui_suivi (etablissement_id, eleve_id, cercle) WHERE clos_le IS NULL;
CREATE INDEX IF NOT EXISTS ent_sui_suivi_pro_idx ON public.ent_sui_suivi (etablissement_id, professionnel_user_id, ouvert_le);

CREATE TABLE IF NOT EXISTS public.ent_sui_consentement (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    eleve_id UUID NOT NULL,
    objet TEXT NOT NULL CHECK (objet IN ('bilan', 'suivi')),
    titulaire_user_id UUID NOT NULL,
    enregistre_par UUID NOT NULL,
    donne_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    retire_le TIMESTAMPTZ,
    CONSTRAINT ent_sui_consentement_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_sui_consentement_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id) ON DELETE RESTRICT
);
CREATE UNIQUE INDEX IF NOT EXISTS ent_sui_consentement_vivant_uq
    ON public.ent_sui_consentement (etablissement_id, eleve_id, objet, titulaire_user_id) WHERE retire_le IS NULL;

CREATE TABLE IF NOT EXISTS public.ent_sui_opposition_eleve (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    eleve_id UUID NOT NULL,
    cercle TEXT NOT NULL CHECK (cercle IN ('psy', 'social')),
    enregistre_par UUID NOT NULL,
    le TIMESTAMPTZ NOT NULL DEFAULT now(),
    leve_le TIMESTAMPTZ,
    CONSTRAINT ent_sui_opposition_eleve_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_sui_opposition_eleve_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id) ON DELETE RESTRICT
);
CREATE UNIQUE INDEX IF NOT EXISTS ent_sui_opposition_eleve_vivante_uq
    ON public.ent_sui_opposition_eleve (etablissement_id, eleve_id, cercle) WHERE leve_le IS NULL;

CREATE TABLE IF NOT EXISTS public.ent_sui_communication (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    eleve_id UUID NOT NULL,
    cercle TEXT NOT NULL CHECK (cercle IN ('psy', 'social')),
    auteur_user_id UUID NOT NULL,
    destinataire_user_id UUID NOT NULL,
    texte TEXT NOT NULL CHECK (char_length(texte) > 0),
    malgre_opposition BOOLEAN NOT NULL DEFAULT false,
    envoye_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_sui_communication_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_sui_communication_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_sui_communication_dest_idx ON public.ent_sui_communication (etablissement_id, destinataire_user_id, envoye_le);
CREATE INDEX IF NOT EXISTS ent_sui_communication_eleve_idx ON public.ent_sui_communication (etablissement_id, eleve_id, envoye_le);

CREATE TABLE IF NOT EXISTS public.ent_sui_acces_majeur (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    eleve_id UUID NOT NULL,
    titulaire_user_id UUID NOT NULL,
    du TIMESTAMPTZ NOT NULL DEFAULT now(),
    revoque_le TIMESTAMPTZ,
    CONSTRAINT ent_sui_acces_majeur_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_sui_acces_majeur_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id) ON DELETE RESTRICT
);
CREATE UNIQUE INDEX IF NOT EXISTS ent_sui_acces_majeur_vivant_uq
    ON public.ent_sui_acces_majeur (etablissement_id, eleve_id, titulaire_user_id) WHERE revoque_le IS NULL;

-- Une colonne de fin (clos_le, retire_le, leve_le, revoque_le) passe de NULL à une valeur, une seule fois ; rien d'autre ne change ;
-- jamais de suppression. Le nom de la colonne est l'argument du déclencheur.
CREATE OR REPLACE FUNCTION public.ent_trg_sui_so5_fin_unique() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp AS $$
DECLARE col TEXT := TG_ARGV[0];
BEGIN
    IF TG_OP IN ('DELETE', 'TRUNCATE') THEN
        RAISE EXCEPTION '% : suppression interdite', TG_TABLE_NAME USING ERRCODE = '23514';
    END IF;
    IF (to_jsonb(NEW) - col) IS DISTINCT FROM (to_jsonb(OLD) - col)
       OR (to_jsonb(OLD) ->> col) IS NOT NULL
       OR (to_jsonb(NEW) ->> col) IS NULL THEN
        RAISE EXCEPTION '% : seule la fin se pose, une fois', TG_TABLE_NAME USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END $$;

DO $$
DECLARE r RECORD;
BEGIN
    FOR r IN SELECT * FROM (VALUES
        ('ent_sui_suivi', 'clos_le'), ('ent_sui_consentement', 'retire_le'),
        ('ent_sui_opposition_eleve', 'leve_le'), ('ent_sui_acces_majeur', 'revoque_le')) AS v(t, c) LOOP
        EXECUTE format('DROP TRIGGER IF EXISTS %I ON public.%I', r.t || '_fin_unique', r.t);
        EXECUTE format('CREATE TRIGGER %I BEFORE UPDATE OR DELETE ON public.%I FOR EACH ROW EXECUTE FUNCTION public.ent_trg_sui_so5_fin_unique(%L)', r.t || '_fin_unique', r.t, r.c);
        EXECUTE format('DROP TRIGGER IF EXISTS %I ON public.%I', r.t || '_truncate', r.t);
        EXECUTE format('CREATE TRIGGER %I BEFORE TRUNCATE ON public.%I FOR EACH STATEMENT EXECUTE FUNCTION public.ent_trg_sui_so5_fin_unique(%L)', r.t || '_truncate', r.t, r.c);
    END LOOP;
END $$;

-- Entretiens et communications : ajout seul.
DO $$
DECLARE t TEXT;
BEGIN
    FOREACH t IN ARRAY ARRAY['ent_sui_entretien', 'ent_sui_communication'] LOOP
        EXECUTE format('DROP TRIGGER IF EXISTS %I ON public.%I', t || '_ajout_seul', t);
        EXECUTE format('CREATE TRIGGER %I BEFORE UPDATE OR DELETE ON public.%I FOR EACH ROW EXECUTE FUNCTION public.ent_trg_ip_ajout_seul()', t || '_ajout_seul', t);
        EXECUTE format('DROP TRIGGER IF EXISTS %I ON public.%I', t || '_truncate', t);
        EXECUTE format('CREATE TRIGGER %I BEFORE TRUNCATE ON public.%I FOR EACH STATEMENT EXECUTE FUNCTION public.ent_trg_ip_ajout_seul()', t || '_truncate', t);
    END LOOP;
END $$;

SELECT ent_rls_poser(ARRAY['ent_sui_entretien', 'ent_sui_suivi', 'ent_sui_consentement', 'ent_sui_opposition_eleve',
                           'ent_sui_communication', 'ent_sui_acces_majeur']);
