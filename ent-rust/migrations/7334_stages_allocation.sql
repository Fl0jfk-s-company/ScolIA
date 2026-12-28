-- 7332 — Socle 39, lot ST6 : allocation de PFMP en mode suivi (`39_STAGES.md` §15.1, STG-290 à STG-294, STG-299,
-- STG-341, STG-358). Décision d'attribution annuelle par élève, état liquidatif par PFMP, pièces et journal. Aucune
-- coordonnée bancaire n'est enregistrée ici : le RIB est saisi directement dans ApLyPro. Additive, rejouable.

CREATE TABLE IF NOT EXISTS public.ent_stage_allocation_attribution (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    eleve_id UUID NOT NULL,
    annee_debut SMALLINT NOT NULL CHECK (annee_debut BETWEEN 2020 AND 2200),
    niveau TEXT NOT NULL CHECK (niveau ~ '^[a-z][a-z0-9_]{1,19}$'),
    annee_entree SMALLINT NOT NULL CHECK (annee_entree BETWEEN 2020 AND 2200),
    forfait_centimes INTEGER NOT NULL CHECK (forfait_centimes >= 0),
    plafond_centimes INTEGER CHECK (plafond_centimes IS NULL OR plafond_centimes >= 0),
    bareme_source TEXT NOT NULL CHECK (length(bareme_source) BETWEEN 1 AND 300),
    cas_particulier TEXT CHECK (cas_particulier IS NULL OR cas_particulier IN ('ase', 'mna', 'tutelle', 'mandat', 'autre')),
    autorisation_le DATE,
    autorisation_par_personne_id UUID,
    autorisation_canal TEXT CHECK (autorisation_canal IS NULL OR autorisation_canal IN ('ent', 'papier')),
    titulaire_personne_id UUID,
    etat TEXT NOT NULL DEFAULT 'proposee' CHECK (etat IN ('proposee', 'validee', 'retiree')),
    motif_retrait TEXT CHECK (motif_retrait IS NULL OR length(motif_retrait) <= 500),
    prepare_par UUID NOT NULL,
    valide_par UUID,
    valide_le TIMESTAMPTZ,
    version INTEGER NOT NULL DEFAULT 1,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_stage_allocation_attribution_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_stage_allocation_attribution_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_stage_allocation_attribution_autorisant_fk FOREIGN KEY (etablissement_id, autorisation_par_personne_id)
        REFERENCES public.ent_personne (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_stage_allocation_attribution_titulaire_fk FOREIGN KEY (etablissement_id, titulaire_personne_id)
        REFERENCES public.ent_personne (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_stage_allocation_attribution_validee_chk CHECK (etat <> 'validee' OR valide_le IS NOT NULL)
);
CREATE UNIQUE INDEX IF NOT EXISTS ent_stage_allocation_attribution_active_uq
    ON public.ent_stage_allocation_attribution (etablissement_id, eleve_id, annee_debut) WHERE etat <> 'retiree';

CREATE TABLE IF NOT EXISTS public.ent_stage_allocation (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    stage_id UUID NOT NULL,
    attribution_id UUID NOT NULL,
    attestation_id UUID NOT NULL,
    jours_attestes INTEGER NOT NULL CHECK (jours_attestes >= 0),
    jours_non_ouvrant INTEGER NOT NULL DEFAULT 0 CHECK (jours_non_ouvrant >= 0),
    jours_payes INTEGER NOT NULL CHECK (jours_payes >= 0),
    forfait_centimes INTEGER NOT NULL CHECK (forfait_centimes >= 0),
    montant_centimes INTEGER NOT NULL CHECK (montant_centimes >= 0),
    ecrete BOOLEAN NOT NULL DEFAULT false,
    rattrapage BOOLEAN NOT NULL DEFAULT false,
    beneficiaire_type TEXT NOT NULL CHECK (beneficiaire_type IN ('eleve', 'titulaire', 'a_traiter')),
    beneficiaire_personne_id UUID,
    signaux TEXT NOT NULL DEFAULT '' CHECK (length(signaux) <= 500),
    etat TEXT NOT NULL DEFAULT 'calculee'
        CHECK (etat IN ('calculee', 'controlee', 'reportee_aplypro', 'versement_constate')),
    echeance DATE NOT NULL,
    montant_aplypro_centimes INTEGER CHECK (montant_aplypro_centimes IS NULL OR montant_aplypro_centimes >= 0),
    calcule_par UUID NOT NULL,
    calcule_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    controle_par UUID,
    controle_le TIMESTAMPTZ,
    reporte_par UUID,
    reporte_le TIMESTAMPTZ,
    verse_le DATE,
    version INTEGER NOT NULL DEFAULT 1,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_stage_allocation_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_stage_allocation_stage_uq UNIQUE (etablissement_id, stage_id),
    CONSTRAINT ent_stage_allocation_stage_fk FOREIGN KEY (etablissement_id, stage_id)
        REFERENCES public.ent_stage (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_stage_allocation_attribution_fk FOREIGN KEY (etablissement_id, attribution_id)
        REFERENCES public.ent_stage_allocation_attribution (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_stage_allocation_attestation_fk FOREIGN KEY (etablissement_id, attestation_id)
        REFERENCES public.ent_stage_attestation (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_stage_allocation_beneficiaire_fk FOREIGN KEY (etablissement_id, beneficiaire_personne_id)
        REFERENCES public.ent_personne (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_stage_allocation_attribution_idx
    ON public.ent_stage_allocation (etablissement_id, attribution_id);

CREATE TABLE IF NOT EXISTS public.ent_stage_allocation_piece (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    attribution_id UUID NOT NULL,
    type_piece TEXT NOT NULL
        CHECK (type_piece IN ('identite', 'filiation', 'rib', 'autorisation', 'convention', 'avenant', 'attestation', 'autre')),
    recue_le DATE NOT NULL,
    reference TEXT CHECK (reference IS NULL OR length(reference) <= 200),
    saisi_par UUID NOT NULL,
    retiree_le TIMESTAMPTZ,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_stage_allocation_piece_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_stage_allocation_piece_attribution_fk FOREIGN KEY (etablissement_id, attribution_id)
        REFERENCES public.ent_stage_allocation_attribution (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_stage_allocation_piece_attribution_idx
    ON public.ent_stage_allocation_piece (etablissement_id, attribution_id);

CREATE TABLE IF NOT EXISTS public.ent_stage_allocation_fait (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    attribution_id UUID NOT NULL,
    stage_id UUID,
    nature TEXT NOT NULL CHECK (length(nature) BETWEEN 1 AND 60),
    detail TEXT CHECK (detail IS NULL OR length(detail) <= 500),
    acteur_user_id UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_stage_allocation_fait_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_stage_allocation_fait_attribution_fk FOREIGN KEY (etablissement_id, attribution_id)
        REFERENCES public.ent_stage_allocation_attribution (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_stage_allocation_fait_attribution_idx
    ON public.ent_stage_allocation_fait (etablissement_id, attribution_id, cree_le);

SELECT ent_rls_poser(ARRAY['ent_stage_allocation_attribution', 'ent_stage_allocation', 'ent_stage_allocation_piece',
                           'ent_stage_allocation_fait']);
