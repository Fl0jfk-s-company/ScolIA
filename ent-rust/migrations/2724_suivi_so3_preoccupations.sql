-- 2724 — Socle 36, lot SO3 « préoccupations entrantes » (36_SUIVI_SOCIAL.md §10.1, §14 SOC-120 à SOC-128 ; R-SOC10, R-SOC11,
-- R-SOC18 ; CSOC-19 à CSOC-22).
--
-- * `ent_sui_preoccupation` : le signalement d'un adulte sur un élève ; ajout seul, texte scellé par la clé applicative. Le socle
--   d'origine (appel, messagerie, main courante…) ne garde que la référence opaque `origine_ref` (R-SOC10).
-- * `ent_sui_preoccupation_prise` : la prise en charge par un destinataire (une seule) ; ajout seul.
-- * `ent_sui_preoccupation_orientation` : la décision humaine de la cellule (IP, signalement, psy, social, veille, sans suite
--   motivée) ; ajout seul, une par préoccupation ; un dossier de protection peut y être lié.
-- * `ent_sui_preoccupation_ajout` : corrections et regroupements (SOC-125, SOC-126) ; corriger = ajouter.
-- * `ent_ip_dossier_preoccupation` : lien d'un dossier d'IP ou de signalement avec ses préoccupations d'origine.
-- Aucun JSON, tableau ni BYTEA. Additive et rejouable. Règle 38 : fin de tableau.

CREATE TABLE IF NOT EXISTS public.ent_sui_preoccupation (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    eleve_id UUID NOT NULL,
    emetteur_user_id UUID NOT NULL,
    origine TEXT NOT NULL CHECK (origine IN ('direct', 'appel', 'message', 'main_courante', 'discipline', 'infirmerie', 'inclusion', 'internat')),
    origine_ref UUID,
    destinataire_cercle TEXT NOT NULL DEFAULT 'protection' CHECK (destinataire_cercle IN ('protection', 'psy', 'social')),
    destinataire_agent_id UUID,
    danger_immediat BOOLEAN NOT NULL DEFAULT false,
    texte TEXT NOT NULL CHECK (char_length(texte) > 0),
    le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_sui_preoccupation_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_sui_preoccupation_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_sui_preoccupation_agent_fk FOREIGN KEY (etablissement_id, destinataire_agent_id)
        REFERENCES public.ent_agent (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_sui_preoccupation_eleve_idx ON public.ent_sui_preoccupation (etablissement_id, eleve_id, le);
CREATE INDEX IF NOT EXISTS ent_sui_preoccupation_emetteur_idx ON public.ent_sui_preoccupation (etablissement_id, emetteur_user_id, le);
CREATE INDEX IF NOT EXISTS ent_sui_preoccupation_destinataire_idx ON public.ent_sui_preoccupation (etablissement_id, destinataire_cercle, le);

CREATE TABLE IF NOT EXISTS public.ent_sui_preoccupation_prise (
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    preoccupation_id UUID NOT NULL,
    prise_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    prise_par_user_id UUID NOT NULL,
    PRIMARY KEY (preoccupation_id),
    CONSTRAINT ent_sui_preoccupation_prise_fk FOREIGN KEY (etablissement_id, preoccupation_id)
        REFERENCES public.ent_sui_preoccupation (etablissement_id, id) ON DELETE RESTRICT
);

CREATE TABLE IF NOT EXISTS public.ent_sui_preoccupation_orientation (
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    preoccupation_id UUID NOT NULL,
    orientation_code TEXT NOT NULL CHECK (orientation_code IN ('ip', 'signalement', 'psy', 'social', 'veille', 'sans_suite')),
    motif_code TEXT CHECK (motif_code IS NULL OR motif_code IN ('sans_objet', 'deja_connu', 'complement_demande', 'traite_ailleurs', 'autre')),
    dossier_id UUID,
    oriente_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    oriente_par_user_id UUID NOT NULL,
    PRIMARY KEY (preoccupation_id),
    CONSTRAINT ent_sui_preoccupation_orientation_fk FOREIGN KEY (etablissement_id, preoccupation_id)
        REFERENCES public.ent_sui_preoccupation (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_sui_preoccupation_orientation_dossier_fk FOREIGN KEY (etablissement_id, dossier_id)
        REFERENCES public.ent_ip_dossier (etablissement_id, id) ON DELETE RESTRICT,
    -- Sans suite : motif codé ; IP et signalement : dossier lié ; les autres : ni l'un ni l'autre.
    CONSTRAINT ent_sui_preoccupation_orientation_coherence_chk CHECK (
        (orientation_code = 'sans_suite' AND motif_code IS NOT NULL AND dossier_id IS NULL)
        OR (orientation_code IN ('ip', 'signalement') AND dossier_id IS NOT NULL AND motif_code IS NULL)
        OR (orientation_code IN ('psy', 'social', 'veille') AND dossier_id IS NULL AND motif_code IS NULL))
);

CREATE TABLE IF NOT EXISTS public.ent_sui_preoccupation_ajout (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    preoccupation_id UUID NOT NULL,
    nature TEXT NOT NULL CHECK (nature IN ('complement', 'eleve_corrige', 'regroupement')),
    texte TEXT,
    eleve_id UUID,
    liee_a_preoccupation_id UUID,
    par_user_id UUID NOT NULL,
    le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_sui_preoccupation_ajout_fk FOREIGN KEY (etablissement_id, preoccupation_id)
        REFERENCES public.ent_sui_preoccupation (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_sui_preoccupation_ajout_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_sui_preoccupation_ajout_liee_fk FOREIGN KEY (etablissement_id, liee_a_preoccupation_id)
        REFERENCES public.ent_sui_preoccupation (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_sui_preoccupation_ajout_coherence_chk CHECK (
        (nature = 'complement' AND texte IS NOT NULL AND eleve_id IS NULL AND liee_a_preoccupation_id IS NULL)
        OR (nature = 'eleve_corrige' AND eleve_id IS NOT NULL AND texte IS NULL AND liee_a_preoccupation_id IS NULL)
        OR (nature = 'regroupement' AND liee_a_preoccupation_id IS NOT NULL AND liee_a_preoccupation_id <> preoccupation_id
            AND texte IS NULL AND eleve_id IS NULL))
);
CREATE INDEX IF NOT EXISTS ent_sui_preoccupation_ajout_idx ON public.ent_sui_preoccupation_ajout (etablissement_id, preoccupation_id, le);

CREATE TABLE IF NOT EXISTS public.ent_ip_dossier_preoccupation (
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    dossier_id UUID NOT NULL,
    preoccupation_id UUID NOT NULL,
    lie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (dossier_id, preoccupation_id),
    CONSTRAINT ent_ip_dossier_preoccupation_dossier_fk FOREIGN KEY (etablissement_id, dossier_id)
        REFERENCES public.ent_ip_dossier (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_ip_dossier_preoccupation_fk FOREIGN KEY (etablissement_id, preoccupation_id)
        REFERENCES public.ent_sui_preoccupation (etablissement_id, id) ON DELETE RESTRICT
);

DO $$
DECLARE
    t TEXT;
BEGIN
    FOREACH t IN ARRAY ARRAY['ent_sui_preoccupation', 'ent_sui_preoccupation_prise', 'ent_sui_preoccupation_orientation',
                             'ent_sui_preoccupation_ajout', 'ent_ip_dossier_preoccupation'] LOOP
        EXECUTE format('DROP TRIGGER IF EXISTS %I ON public.%I', t || '_ajout_seul', t);
        EXECUTE format('CREATE TRIGGER %I BEFORE UPDATE OR DELETE ON public.%I FOR EACH ROW EXECUTE FUNCTION public.ent_trg_ip_ajout_seul()',
                       t || '_ajout_seul', t);
        EXECUTE format('DROP TRIGGER IF EXISTS %I ON public.%I', t || '_truncate', t);
        EXECUTE format('CREATE TRIGGER %I BEFORE TRUNCATE ON public.%I FOR EACH STATEMENT EXECUTE FUNCTION public.ent_trg_ip_ajout_seul()',
                       t || '_truncate', t);
    END LOOP;
END
$$;

SELECT ent_rls_poser(ARRAY['ent_sui_preoccupation', 'ent_sui_preoccupation_prise', 'ent_sui_preoccupation_orientation',
                           'ent_sui_preoccupation_ajout', 'ent_ip_dossier_preoccupation']);
