-- 7327 — Socle 39, lot ST5 : attestation de stage (`39_STAGES.md` §14, STG-284 à STG-286). Les données figées de
-- l'attestation, son document et son circuit (socle 7), et les contestations des jours. Une correction est une
-- nouvelle ligne : la précédente passe « remplacee ». Additive, rejouable, RLS posée.

CREATE TABLE IF NOT EXISTS public.ent_stage_attestation (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    stage_id UUID NOT NULL,
    numero INTEGER NOT NULL DEFAULT 1 CHECK (numero >= 1),
    etat TEXT NOT NULL DEFAULT 'a_signer' CHECK (etat IN ('a_signer', 'signee', 'remplacee')),
    document_id UUID NOT NULL,
    circuit_id UUID NOT NULL,
    contact_id UUID NOT NULL,
    jours_prevus INTEGER NOT NULL CHECK (jours_prevus >= 0),
    jours_effectifs INTEGER NOT NULL CHECK (jours_effectifs >= 0),
    jours_absents DATE[] NOT NULL DEFAULT '{}',
    semaines_dixiemes INTEGER NOT NULL CHECK (semaines_dixiemes >= 0),
    activites TEXT[] NOT NULL DEFAULT '{}',
    motif_correction TEXT CHECK (motif_correction IS NULL OR char_length(motif_correction) <= 500),
    cree_par UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    signee_le TIMESTAMPTZ,
    CONSTRAINT ent_stage_attestation_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_stage_attestation_stage_fk FOREIGN KEY (etablissement_id, stage_id)
        REFERENCES public.ent_stage (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_stage_attestation_document_fk FOREIGN KEY (etablissement_id, document_id)
        REFERENCES public.ent_doc_document (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_stage_attestation_circuit_fk FOREIGN KEY (etablissement_id, circuit_id)
        REFERENCES public.ent_doc_circuit (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_stage_attestation_contact_fk FOREIGN KEY (etablissement_id, contact_id)
        REFERENCES public.ent_entreprise_contact (etablissement_id, id) ON DELETE RESTRICT
);
CREATE UNIQUE INDEX IF NOT EXISTS ent_stage_attestation_active_uq
    ON public.ent_stage_attestation (etablissement_id, stage_id) WHERE etat <> 'remplacee';
CREATE INDEX IF NOT EXISTS ent_stage_attestation_stage_idx
    ON public.ent_stage_attestation (etablissement_id, stage_id, numero);
CREATE INDEX IF NOT EXISTS ent_stage_attestation_circuit_idx
    ON public.ent_stage_attestation (etablissement_id, circuit_id);

CREATE TABLE IF NOT EXISTS public.ent_stage_contestation (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    stage_id UUID NOT NULL,
    attestation_id UUID NOT NULL,
    auteur TEXT NOT NULL CHECK (auteur IN ('eleve', 'responsable', 'referent')),
    auteur_user_id UUID NOT NULL,
    jours DATE[] NOT NULL DEFAULT '{}',
    motif TEXT NOT NULL CHECK (char_length(motif) BETWEEN 1 AND 1000),
    etat TEXT NOT NULL DEFAULT 'ouverte' CHECK (etat IN ('ouverte', 'acceptee', 'rejetee')),
    reponse TEXT CHECK (reponse IS NULL OR char_length(reponse) <= 1000),
    traite_par UUID,
    traite_le TIMESTAMPTZ,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_stage_contestation_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_stage_contestation_traite_chk CHECK ((etat = 'ouverte') = (traite_le IS NULL)),
    CONSTRAINT ent_stage_contestation_attestation_fk FOREIGN KEY (etablissement_id, attestation_id)
        REFERENCES public.ent_stage_attestation (etablissement_id, id) ON DELETE CASCADE,
    CONSTRAINT ent_stage_contestation_stage_fk FOREIGN KEY (etablissement_id, stage_id)
        REFERENCES public.ent_stage (etablissement_id, id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS ent_stage_contestation_stage_idx
    ON public.ent_stage_contestation (etablissement_id, stage_id, cree_le);

SELECT ent_rls_poser(ARRAY['ent_stage_attestation', 'ent_stage_contestation']);
