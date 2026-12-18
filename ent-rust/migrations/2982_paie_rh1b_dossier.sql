-- 2982 — Socle 49 (paie et administration du personnel), lot RH1b : pièces attendues par type de contrat, pièces déposées au
-- dossier du salarié (`docs/socles/49_PAIE.md` §25, RHP-110, RHP-111). Les pièces sont des DOCUMENTS du socle 7 (domaine « rh »,
-- sujet = l'agent) : la brique ne garde que le lien, la nature de pièce et les dates de validité. Aucune pièce médicale ni
-- disciplinaire (liste fermée). Aucune colonne JSON ni tableau (D-036). Additive et rejouable.

-- ───────────────────────── 1. Pièces attendues, par type de contrat ─────────────────────────
CREATE TABLE IF NOT EXISTS public.ent_rh_piece_attendue (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    type_contrat TEXT NOT NULL CHECK (type_contrat IN ('cdi', 'cdd', 'alternance', 'vacation', 'autre')),
    nature_piece TEXT NOT NULL CHECK (nature_piece IN (
        'identite', 'titre_sejour', 'carte_vitale', 'rib', 'diplome', 'casier_b3', 'justificatif_domicile',
        'contrat_signe', 'photo_identite', 'attestation_formation')),
    obligatoire BOOLEAN NOT NULL DEFAULT true,
    cree_par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_rh_piece_attendue_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_rh_piece_attendue_uq UNIQUE (etablissement_id, type_contrat, nature_piece)
);

-- ───────────────────────── 2. Pièces déposées au dossier ─────────────────────────
CREATE TABLE IF NOT EXISTS public.ent_rh_dossier_piece (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    salarie_id UUID NOT NULL,
    nature_piece TEXT NOT NULL CHECK (nature_piece IN (
        'identite', 'titre_sejour', 'carte_vitale', 'rib', 'diplome', 'casier_b3', 'justificatif_domicile',
        'contrat_signe', 'photo_identite', 'attestation_formation')),
    document_id UUID NOT NULL,
    valide_du DATE,
    expire_le DATE,
    depose_par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    depose_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    retiree_le TIMESTAMPTZ,
    retiree_par_user_id UUID REFERENCES public.ent_user (id),
    CONSTRAINT ent_rh_dossier_piece_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_rh_dossier_piece_salarie_fk FOREIGN KEY (etablissement_id, salarie_id)
        REFERENCES public.ent_rh_salarie (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_rh_dossier_piece_document_fk FOREIGN KEY (etablissement_id, document_id)
        REFERENCES public.ent_doc_document (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_rh_dossier_piece_dates_chk CHECK (valide_du IS NULL OR expire_le IS NULL OR expire_le >= valide_du),
    CONSTRAINT ent_rh_dossier_piece_retrait_chk CHECK ((retiree_le IS NULL) = (retiree_par_user_id IS NULL))
);
-- Une seule pièce active par nature et par salarié ; un même document ne sert qu'une fois.
CREATE UNIQUE INDEX IF NOT EXISTS ent_rh_dossier_piece_active_uq
    ON public.ent_rh_dossier_piece (etablissement_id, salarie_id, nature_piece) WHERE retiree_le IS NULL;
CREATE UNIQUE INDEX IF NOT EXISTS ent_rh_dossier_piece_document_uq
    ON public.ent_rh_dossier_piece (etablissement_id, document_id) WHERE retiree_le IS NULL;

-- ───────────────────────── 3. Journal : nouveaux gestes ─────────────────────────
ALTER TABLE public.ent_rh_journal DROP CONSTRAINT IF EXISTS ent_rh_journal_action_check;
ALTER TABLE public.ent_rh_journal ADD CONSTRAINT ent_rh_journal_action_check CHECK (action IN (
    'employeur_declare', 'salarie_enrole', 'nir_lu', 'iban_lu', 'iban_demande', 'iban_valide', 'iban_refuse',
    'pieces_parametrees', 'piece_deposee', 'piece_retiree', 'dossier_lu'));

SELECT ent_rls_poser(ARRAY['ent_rh_piece_attendue', 'ent_rh_dossier_piece']);
