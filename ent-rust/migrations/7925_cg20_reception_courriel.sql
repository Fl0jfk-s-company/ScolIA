-- 7925 — Socle 48, lots CG20 (réception des factures par courriel, CGA-372 et CGA-373, R-CG91) et CG21 (lecture des scans).
-- Aucun compte de messagerie n'est ouvert : le message arrive par la même fonction qu'utilisera le futur relevé (aujourd'hui,
-- simulation depuis l'écran). Un expéditeur inconnu va en quarantaine : ses pièces jointes ne sont pas lues tant qu'une personne
-- ne l'a pas accepté. Rien ne s'enregistre en comptabilité sans validation humaine. Additive et rejouable.

-- Réglage par établissement.
CREATE TABLE IF NOT EXISTS public.ent_cg_reception_reglage (
    etablissement_id UUID PRIMARY KEY CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    adresse TEXT CHECK (adresse IS NULL OR (length(adresse) <= 160 AND adresse ~ '^[^@\s]+@[^@\s]+\.[^@\s]+$')),
    actif BOOLEAN NOT NULL DEFAULT TRUE,
    contacts_fournisseurs BOOLEAN NOT NULL DEFAULT TRUE,
    jours_quarantaine SMALLINT NOT NULL DEFAULT 30 CHECK (jours_quarantaine BETWEEN 1 AND 180),
    lecture_scans BOOLEAN NOT NULL DEFAULT TRUE,
    maj_par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    maj_le TIMESTAMPTZ NOT NULL
);

-- Expéditeurs acceptés : une adresse, ou tout un domaine (`@fournisseur.fr`). Jamais supprimés : retirés.
CREATE TABLE IF NOT EXISTS public.ent_cg_reception_expediteur (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    motif TEXT NOT NULL CHECK (length(motif) BETWEEN 4 AND 160 AND motif = lower(motif) AND motif ~ '^([^@\s]+)?@[^@\s]+\.[^@\s]+$'),
    fournisseur_id UUID,
    actif BOOLEAN NOT NULL DEFAULT TRUE,
    cree_par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    cree_le TIMESTAMPTZ NOT NULL,
    CONSTRAINT ent_cg_reception_expediteur_uq UNIQUE (etablissement_id, motif),
    CONSTRAINT ent_cg_reception_expediteur_fk FOREIGN KEY (etablissement_id, fournisseur_id)
        REFERENCES public.ent_cg_fournisseur (etablissement_id, id) ON DELETE RESTRICT
);

-- Messages reçus. Le message brut est un objet immuable ; un message déjà reçu (même empreinte) n'entre qu'une fois.
CREATE TABLE IF NOT EXISTS public.ent_cg_courriel_recu (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    entite_id UUID NOT NULL,
    sha256 TEXT NOT NULL CHECK (sha256 ~ '^[0-9a-f]{64}$'),
    cle_objet TEXT NOT NULL,
    message_id TEXT CHECK (message_id IS NULL OR length(message_id) <= 300),
    expediteur TEXT NOT NULL CHECK (length(expediteur) BETWEEN 3 AND 200),
    objet TEXT NOT NULL CHECK (length(objet) <= 300),
    nb_pieces INTEGER NOT NULL CHECK (nb_pieces >= 0),
    etat TEXT NOT NULL CHECK (etat IN ('quarantaine', 'a_traiter', 'traite', 'rejete')),
    motif TEXT CHECK (motif IS NULL OR length(btrim(motif)) BETWEEN 1 AND 300),
    recu_par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    recu_le TIMESTAMPTZ NOT NULL,
    traite_par_user_id UUID REFERENCES public.ent_user (id),
    traite_le TIMESTAMPTZ,
    CONSTRAINT ent_cg_courriel_recu_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_cg_courriel_recu_empreinte_uq UNIQUE (etablissement_id, entite_id, sha256)
);
CREATE INDEX IF NOT EXISTS ent_cg_courriel_recu_etat_idx ON public.ent_cg_courriel_recu (etablissement_id, entite_id, etat, recu_le DESC);

CREATE OR REPLACE FUNCTION public.ent_trg_cg_courriel_recu_garde() RETURNS trigger AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'message reçu : jamais supprimé';
    END IF;
    IF NEW.sha256 <> OLD.sha256 OR NEW.cle_objet <> OLD.cle_objet OR NEW.expediteur <> OLD.expediteur OR NEW.entite_id <> OLD.entite_id
       OR NEW.recu_le <> OLD.recu_le OR NEW.recu_par_user_id <> OLD.recu_par_user_id THEN
        RAISE EXCEPTION 'message reçu : l''original est immuable';
    END IF;
    IF OLD.etat IN ('traite', 'rejete') AND NEW.etat <> OLD.etat THEN
        RAISE EXCEPTION 'message reçu : état % définitif', OLD.etat;
    END IF;
    RETURN NEW;
END
$$ LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp;
DROP TRIGGER IF EXISTS ent_cg_courriel_recu_garde ON public.ent_cg_courriel_recu;
CREATE TRIGGER ent_cg_courriel_recu_garde BEFORE UPDATE OR DELETE ON public.ent_cg_courriel_recu
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_cg_courriel_recu_garde();

-- Ce que chaque pièce jointe est devenue : une pièce entrante, ou le motif pour lequel elle n'en est pas une.
CREATE TABLE IF NOT EXISTS public.ent_cg_courriel_piece (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    courriel_id UUID NOT NULL,
    rang INTEGER NOT NULL CHECK (rang >= 1),
    nom TEXT NOT NULL CHECK (length(nom) BETWEEN 1 AND 120),
    piece_id UUID,
    refus TEXT CHECK (refus IS NULL OR length(btrim(refus)) BETWEEN 1 AND 300),
    cree_le TIMESTAMPTZ NOT NULL,
    CONSTRAINT ent_cg_courriel_piece_uq UNIQUE (etablissement_id, courriel_id, rang),
    CONSTRAINT ent_cg_courriel_piece_issue_chk CHECK ((piece_id IS NULL) <> (refus IS NULL)),
    CONSTRAINT ent_cg_courriel_piece_courriel_fk FOREIGN KEY (etablissement_id, courriel_id)
        REFERENCES public.ent_cg_courriel_recu (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_cg_courriel_piece_piece_fk FOREIGN KEY (etablissement_id, piece_id)
        REFERENCES public.ent_cg_piece_entrante (etablissement_id, id) ON DELETE RESTRICT
);
DROP TRIGGER IF EXISTS ent_cg_courriel_piece_ajout_seul ON public.ent_cg_courriel_piece;
CREATE TRIGGER ent_cg_courriel_piece_ajout_seul BEFORE UPDATE OR DELETE ON public.ent_cg_courriel_piece
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_cg_ajout_seul();

SELECT ent_rls_poser(ARRAY['ent_cg_reception_reglage', 'ent_cg_reception_expediteur', 'ent_cg_courriel_recu', 'ent_cg_courriel_piece']);

-- Pièces entrantes : canal « courriel » (liste complète) et texte reconnu sur un scan.
ALTER TABLE public.ent_cg_piece_entrante DROP CONSTRAINT IF EXISTS ent_cg_piece_entrante_canal_check;
ALTER TABLE public.ent_cg_piece_entrante ADD CONSTRAINT ent_cg_piece_entrante_canal_check CHECK (canal IN ('web', 'mobile', 'courriel'));
ALTER TABLE public.ent_cg_piece_entrante ADD COLUMN IF NOT EXISTS texte_ocr BOOLEAN NOT NULL DEFAULT FALSE;

DO $$
DECLARE
    v_def TEXT;
    v_actions TEXT[];
BEGIN
    SELECT pg_get_constraintdef(c.oid) INTO v_def FROM pg_constraint c
     WHERE c.conrelid = 'public.ent_cg_geste'::regclass AND c.conname = 'ent_cg_geste_action_check';
    SELECT COALESCE(array_agg(DISTINCT m[1]), ARRAY[]::TEXT[]) INTO v_actions
      FROM regexp_matches(COALESCE(v_def, ''), '([a-z][a-z0-9]*_[a-z_0-9]+)', 'g') AS m;
    v_actions := v_actions || ARRAY['courriel_recu', 'courriel_accepte', 'courriel_rejete', 'reception_reglee', 'expediteur_accepte',
                                    'expediteur_retire'];
    ALTER TABLE public.ent_cg_geste DROP CONSTRAINT IF EXISTS ent_cg_geste_action_check;
    EXECUTE format('ALTER TABLE public.ent_cg_geste ADD CONSTRAINT ent_cg_geste_action_check CHECK (action = ANY (%L::text[]))',
                   (SELECT array_agg(DISTINCT a) FROM unnest(v_actions) AS a));
END
$$;
