-- 2725 — Socle 36, lot SO4 « demandes et rendez-vous » (36_SUIVI_SOCIAL.md §14.4 SOC-150 à SOC-160 ; R-SOC7, R-SOC11 ; CSOC-28,
-- CSOC-29, CSOC-36).
--
-- * `ent_sui_demande` : « je voudrais parler à quelqu'un » (SOC-150) ou pour un camarade (SOC-152, CSOC-36). Aucun motif exigé ; message
--   libre facultatif, scellé. Ajout seul. Le destinataire est un type (psychologue, assistant social, infirmerie, CPE) ou un adulte de
--   confiance désigné par l'établissement. Aucun avis aux parents.
-- * `ent_sui_demande_suite` : prise en charge (une seule), réponse à l'élève (texte scellé), redirection, clôture (une seule). Ajout seul.
-- * `ent_sui_rdv` : rendez-vous proposé par le professionnel, confirmé ou refusé par l'élève, puis tenu, annulé ou manqué ; états tenus
--   par déclencheur (jamais en arrière), pas de chevauchement pour un même professionnel (N-1). Invisible des parents (R-SOC7).
-- Aucun JSON, tableau ni BYTEA. Additive et rejouable. Règle 38 : fin de tableau.

CREATE EXTENSION IF NOT EXISTS btree_gist;

CREATE TABLE IF NOT EXISTS public.ent_sui_demande (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    eleve_id UUID NOT NULL,
    demandeur_user_id UUID NOT NULL,
    pour_camarade BOOLEAN NOT NULL DEFAULT false,
    destinataire_type TEXT NOT NULL CHECK (destinataire_type IN ('psy', 'social', 'infirmerie', 'cpe', 'adulte_confiance')),
    destinataire_agent_id UUID,
    message TEXT CHECK (message IS NULL OR char_length(message) > 0),
    le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_sui_demande_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_sui_demande_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_sui_demande_agent_fk FOREIGN KEY (etablissement_id, destinataire_agent_id)
        REFERENCES public.ent_agent (etablissement_id, id) ON DELETE RESTRICT,
    -- Un adulte de confiance se nomme ; les autres destinataires se désignent par leur fonction.
    CONSTRAINT ent_sui_demande_agent_chk CHECK ((destinataire_type = 'adulte_confiance') = (destinataire_agent_id IS NOT NULL))
);
CREATE INDEX IF NOT EXISTS ent_sui_demande_eleve_idx ON public.ent_sui_demande (etablissement_id, eleve_id, le);
CREATE INDEX IF NOT EXISTS ent_sui_demande_destinataire_idx ON public.ent_sui_demande (etablissement_id, destinataire_type, le);

CREATE TABLE IF NOT EXISTS public.ent_sui_demande_suite (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    demande_id UUID NOT NULL,
    nature TEXT NOT NULL CHECK (nature IN ('prise', 'reponse', 'redirection', 'cloture')),
    texte TEXT CHECK (texte IS NULL OR char_length(texte) > 0),
    vers_type TEXT CHECK (vers_type IS NULL OR vers_type IN ('psy', 'social', 'infirmerie', 'cpe', 'adulte_confiance')),
    par_user_id UUID NOT NULL,
    le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_sui_demande_suite_fk FOREIGN KEY (etablissement_id, demande_id)
        REFERENCES public.ent_sui_demande (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_sui_demande_suite_coherence_chk CHECK (
        (nature = 'reponse' AND texte IS NOT NULL AND vers_type IS NULL)
        OR (nature = 'redirection' AND vers_type IS NOT NULL AND texte IS NULL)
        OR (nature IN ('prise', 'cloture') AND texte IS NULL AND vers_type IS NULL))
);
CREATE UNIQUE INDEX IF NOT EXISTS ent_sui_demande_suite_prise_uq ON public.ent_sui_demande_suite (demande_id) WHERE nature = 'prise';
CREATE UNIQUE INDEX IF NOT EXISTS ent_sui_demande_suite_cloture_uq ON public.ent_sui_demande_suite (demande_id) WHERE nature = 'cloture';
CREATE INDEX IF NOT EXISTS ent_sui_demande_suite_demande_idx ON public.ent_sui_demande_suite (etablissement_id, demande_id, le);

CREATE TABLE IF NOT EXISTS public.ent_sui_rdv (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    eleve_id UUID NOT NULL,
    demande_id UUID,
    professionnel_user_id UUID NOT NULL,
    debut TIMESTAMPTZ NOT NULL,
    fin TIMESTAMPTZ NOT NULL,
    etat TEXT NOT NULL DEFAULT 'propose' CHECK (etat IN ('propose', 'confirme', 'annule', 'absent', 'tenu')),
    etat_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_sui_rdv_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_sui_rdv_duree_chk CHECK (fin > debut AND fin - debut <= interval '4 hours'),
    CONSTRAINT ent_sui_rdv_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_sui_rdv_demande_fk FOREIGN KEY (etablissement_id, demande_id)
        REFERENCES public.ent_sui_demande (etablissement_id, id) ON DELETE RESTRICT
);
-- Un professionnel n'a pas deux rendez-vous vivants qui se chevauchent.
ALTER TABLE public.ent_sui_rdv DROP CONSTRAINT IF EXISTS ent_sui_rdv_chevauchement_excl;
ALTER TABLE public.ent_sui_rdv ADD CONSTRAINT ent_sui_rdv_chevauchement_excl
    EXCLUDE USING gist (etablissement_id WITH =, professionnel_user_id WITH =, tstzrange(debut, fin) WITH &&)
    WHERE (etat IN ('propose', 'confirme'));
CREATE INDEX IF NOT EXISTS ent_sui_rdv_eleve_idx ON public.ent_sui_rdv (etablissement_id, eleve_id, debut);
CREATE INDEX IF NOT EXISTS ent_sui_rdv_pro_idx ON public.ent_sui_rdv (etablissement_id, professionnel_user_id, debut);

-- Rendez-vous : seul l'état avance (proposé → confirmé ou annulé ; confirmé → annulé, absent, tenu) ; jamais de suppression.
CREATE OR REPLACE FUNCTION public.ent_trg_sui_rdv_garde() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp AS $$
BEGIN
    IF TG_OP IN ('DELETE', 'TRUNCATE') THEN
        RAISE EXCEPTION 'ent_sui_rdv : suppression interdite' USING ERRCODE = '23514';
    END IF;
    IF NEW.id IS DISTINCT FROM OLD.id OR NEW.etablissement_id IS DISTINCT FROM OLD.etablissement_id
       OR NEW.eleve_id IS DISTINCT FROM OLD.eleve_id OR NEW.demande_id IS DISTINCT FROM OLD.demande_id
       OR NEW.professionnel_user_id IS DISTINCT FROM OLD.professionnel_user_id
       OR NEW.debut IS DISTINCT FROM OLD.debut OR NEW.fin IS DISTINCT FROM OLD.fin
       OR NEW.cree_le IS DISTINCT FROM OLD.cree_le THEN
        RAISE EXCEPTION 'ent_sui_rdv : seul l''état change' USING ERRCODE = '23514';
    END IF;
    IF NEW.etat IS DISTINCT FROM OLD.etat AND NOT (
        (OLD.etat = 'propose' AND NEW.etat IN ('confirme', 'annule'))
        OR (OLD.etat = 'confirme' AND NEW.etat IN ('annule', 'absent', 'tenu'))) THEN
        RAISE EXCEPTION 'ent_sui_rdv : transition % -> % refusée', OLD.etat, NEW.etat USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END $$;
DROP TRIGGER IF EXISTS ent_sui_rdv_garde ON public.ent_sui_rdv;
CREATE TRIGGER ent_sui_rdv_garde BEFORE UPDATE OR DELETE ON public.ent_sui_rdv
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_sui_rdv_garde();
DROP TRIGGER IF EXISTS ent_sui_rdv_truncate ON public.ent_sui_rdv;
CREATE TRIGGER ent_sui_rdv_truncate BEFORE TRUNCATE ON public.ent_sui_rdv
    FOR EACH STATEMENT EXECUTE FUNCTION public.ent_trg_sui_rdv_garde();

-- Demandes et suites : ajout seul.
DO $$
DECLARE t TEXT;
BEGIN
    FOREACH t IN ARRAY ARRAY['ent_sui_demande', 'ent_sui_demande_suite'] LOOP
        EXECUTE format('DROP TRIGGER IF EXISTS %I ON public.%I', t || '_ajout_seul', t);
        EXECUTE format('CREATE TRIGGER %I BEFORE UPDATE OR DELETE ON public.%I FOR EACH ROW EXECUTE FUNCTION public.ent_trg_ip_ajout_seul()', t || '_ajout_seul', t);
        EXECUTE format('DROP TRIGGER IF EXISTS %I ON public.%I', t || '_truncate', t);
        EXECUTE format('CREATE TRIGGER %I BEFORE TRUNCATE ON public.%I FOR EACH STATEMENT EXECUTE FUNCTION public.ent_trg_ip_ajout_seul()', t || '_truncate', t);
    END LOOP;
END $$;

SELECT ent_rls_poser(ARRAY['ent_sui_demande', 'ent_sui_demande_suite', 'ent_sui_rdv']);
