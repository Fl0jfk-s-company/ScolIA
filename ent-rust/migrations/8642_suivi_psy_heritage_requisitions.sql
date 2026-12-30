-- 8642 — Socle 36 : sort des notes héritées du psychologue (SOC-182, SOC-183) et registre des réquisitions judiciaires
-- (SOC-244, CSOC-27).
--
-- * `ent_sui_heritage_decision` : procès-verbal sans contenu (conservée en attendant le cabinet, ou détruite).
-- * L'instantané du dossier psychologue reste figé, sauf dans une transaction de destruction, où la seule note se vide.
-- * `ent_sui_requisition` et sa réponse : références et dates, aucun contenu ; ajout seul.
-- Additive et rejouable.

CREATE TABLE IF NOT EXISTS public.ent_sui_heritage_decision (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    eleve_id UUID NOT NULL,
    source TEXT NOT NULL CHECK (source IN ('dossier', 'entretien')),
    source_id UUID NOT NULL,
    decision TEXT NOT NULL CHECK (decision IN ('conservee', 'detruite')),
    par_user_id UUID NOT NULL,
    le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_sui_heritage_decision_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_sui_heritage_decision_idx ON public.ent_sui_heritage_decision (etablissement_id, source_id, le);

CREATE OR REPLACE FUNCTION public.ent_trg_psy_dossier_instantane_ajout_seul() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp AS $$
BEGIN
    -- Règle de 2720, conservée : la destruction du dossier lui-même (parent déjà supprimé, cascade) emporte ses instantanés.
    IF TG_OP = 'DELETE' AND NOT EXISTS (SELECT 1 FROM public.ent_psy_dossier d WHERE d.id = OLD.dossier_id) THEN
        RETURN OLD;
    END IF;
    IF TG_OP = 'UPDATE' AND COALESCE(current_setting('ent.sui_destruction', true), '') = 'on'
       AND COALESCE(to_jsonb(NEW) ->> 'note_confidentielle', '') = ''
       AND (to_jsonb(NEW) - 'note_confidentielle') = (to_jsonb(OLD) - 'note_confidentielle') THEN
        RETURN NEW;
    END IF;
    RAISE EXCEPTION 'instantané du dossier psychologue figé (ajout seul)' USING ERRCODE = 'check_violation';
END
$$;

CREATE TABLE IF NOT EXISTS public.ent_sui_requisition (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    eleve_id UUID NOT NULL,
    reference TEXT NOT NULL CHECK (char_length(reference) BETWEEN 1 AND 100),
    autorite TEXT NOT NULL CHECK (char_length(autorite) BETWEEN 1 AND 200),
    recue_le DATE NOT NULL,
    saisie_par_user_id UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_sui_requisition_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_sui_requisition_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id) ON DELETE RESTRICT
);

CREATE TABLE IF NOT EXISTS public.ent_sui_requisition_reponse (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    requisition_id UUID NOT NULL,
    repondue_le DATE NOT NULL,
    moyen TEXT NOT NULL CHECK (moyen IN ('courrier', 'main_propre', 'courriel_securise')),
    preuve_session_id UUID NOT NULL,
    par_user_id UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_sui_requisition_reponse_uq UNIQUE (requisition_id),
    CONSTRAINT ent_sui_requisition_reponse_fk FOREIGN KEY (etablissement_id, requisition_id)
        REFERENCES public.ent_sui_requisition (etablissement_id, id) ON DELETE RESTRICT
);

DO $$
DECLARE
    t TEXT;
BEGIN
    FOREACH t IN ARRAY ARRAY['ent_sui_heritage_decision', 'ent_sui_requisition', 'ent_sui_requisition_reponse'] LOOP
        EXECUTE format('DROP TRIGGER IF EXISTS %I ON public.%I', t || '_ajout_seul', t);
        EXECUTE format('CREATE TRIGGER %I BEFORE UPDATE OR DELETE ON public.%I FOR EACH ROW EXECUTE FUNCTION public.ent_trg_ip_ajout_seul()',
                       t || '_ajout_seul', t);
        EXECUTE format('DROP TRIGGER IF EXISTS %I ON public.%I', t || '_truncate', t);
        EXECUTE format('CREATE TRIGGER %I BEFORE TRUNCATE ON public.%I FOR EACH STATEMENT EXECUTE FUNCTION public.ent_trg_ip_ajout_seul()',
                       t || '_truncate', t);
    END LOOP;
END
$$;

SELECT ent_rls_poser(ARRAY['ent_sui_heritage_decision', 'ent_sui_requisition', 'ent_sui_requisition_reponse']);
