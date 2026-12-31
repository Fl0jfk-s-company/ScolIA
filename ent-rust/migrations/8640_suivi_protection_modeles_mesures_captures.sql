-- 8640 — Socle 36 : modèles départementaux d'IP (SOC-105, S-2721), mesure de protection connue avec contact ASE
-- (SOC-309, SOC-310, R-SOC36) et captures jointes à une préoccupation (SOC-302).
--
-- * `ent_ip_modele` : ajout seul, une nouvelle version par chargement ; la dernière d'une démarche fait foi. Aucune donnée d'élève.
-- * `ent_sui_mesure_connue` : qui joindre à l'aide sociale à l'enfance pour un élève. Aucun motif, aucun détail. La fin se pose une fois.
-- * `ent_sui_preoccupation_piece` : capture du coffre jointe par l'émetteur ; ajout seul, détruite avec la préoccupation.
-- Additive et rejouable.

CREATE TABLE IF NOT EXISTS public.ent_ip_modele (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    nature TEXT NOT NULL CHECK (nature IN ('ip', 'signalement')),
    numero INTEGER NOT NULL CHECK (numero >= 1),
    libelle TEXT NOT NULL CHECK (char_length(libelle) BETWEEN 1 AND 200),
    texte TEXT NOT NULL CHECK (char_length(texte) BETWEEN 1 AND 20000),
    cree_par_user_id UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_ip_modele_numero_uq UNIQUE (etablissement_id, nature, numero)
);

CREATE TABLE IF NOT EXISTS public.ent_sui_mesure_connue (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    eleve_id UUID NOT NULL,
    type_code TEXT NOT NULL CHECK (type_code IN ('placement', 'mesure_educative')),
    contact_nom TEXT NOT NULL CHECK (char_length(contact_nom) BETWEEN 1 AND 200),
    contact_telephone TEXT CHECK (contact_telephone IS NULL OR char_length(contact_telephone) BETWEEN 1 AND 40),
    contact_courriel TEXT CHECK (contact_courriel IS NULL OR char_length(contact_courriel) BETWEEN 3 AND 200),
    depuis DATE NOT NULL,
    fin_le DATE,
    saisi_par_user_id UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_sui_mesure_connue_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_sui_mesure_connue_eleve_idx ON public.ent_sui_mesure_connue (etablissement_id, eleve_id);

CREATE TABLE IF NOT EXISTS public.ent_sui_preoccupation_piece (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    preoccupation_id UUID NOT NULL,
    objet_id UUID NOT NULL,
    ajoutee_par_user_id UUID NOT NULL,
    le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_sui_preoccupation_piece_pre_fk FOREIGN KEY (etablissement_id, preoccupation_id)
        REFERENCES public.ent_sui_preoccupation (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_sui_preoccupation_piece_objet_fk FOREIGN KEY (etablissement_id, objet_id)
        REFERENCES public.ent_objet (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_sui_preoccupation_piece_uq UNIQUE (preoccupation_id, objet_id)
);

DO $$
DECLARE
    t TEXT;
BEGIN
    FOREACH t IN ARRAY ARRAY['ent_ip_modele', 'ent_sui_preoccupation_piece'] LOOP
        EXECUTE format('DROP TRIGGER IF EXISTS %I ON public.%I', t || '_ajout_seul', t);
        EXECUTE format('CREATE TRIGGER %I BEFORE UPDATE OR DELETE ON public.%I FOR EACH ROW EXECUTE FUNCTION public.ent_trg_ip_ajout_seul()',
                       t || '_ajout_seul', t);
        EXECUTE format('DROP TRIGGER IF EXISTS %I ON public.%I', t || '_truncate', t);
        EXECUTE format('CREATE TRIGGER %I BEFORE TRUNCATE ON public.%I FOR EACH STATEMENT EXECUTE FUNCTION public.ent_trg_ip_ajout_seul()',
                       t || '_truncate', t);
    END LOOP;
END
$$;

CREATE OR REPLACE FUNCTION public.ent_trg_sui_mesure_connue() RETURNS trigger AS $$
BEGIN
    -- Destruction à l'échéance (socle 36, SO11) : même exception que les autres tables du suivi (2729).
    IF TG_OP = 'DELETE' AND COALESCE(current_setting('ent.sui_destruction', true), '') = 'on' THEN
        RETURN OLD;
    END IF;
    IF TG_OP = 'DELETE' OR OLD.fin_le IS NOT NULL OR (to_jsonb(NEW) - 'fin_le') IS DISTINCT FROM (to_jsonb(OLD) - 'fin_le') THEN
        RAISE EXCEPTION 'ent_sui_mesure_connue : seule la fin se pose, une fois';
    END IF;
    RETURN NEW;
END
$$ LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp;
DROP TRIGGER IF EXISTS ent_sui_mesure_connue_fin ON public.ent_sui_mesure_connue;
CREATE TRIGGER ent_sui_mesure_connue_fin BEFORE UPDATE OR DELETE ON public.ent_sui_mesure_connue
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_sui_mesure_connue();

SELECT ent_rls_poser(ARRAY['ent_ip_modele', 'ent_sui_mesure_connue', 'ent_sui_preoccupation_piece']);
