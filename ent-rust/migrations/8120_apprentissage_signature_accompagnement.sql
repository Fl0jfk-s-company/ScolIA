-- Socle 51, lot PBA7 : signature du contrat par les titulaires d'un apprenti mineur (PBA-192) et accompagnement d'un
-- apprenti en rupture (PBA-197, L6231-2). La signature est un accord horodaté dans l'ENT (ou constaté sur papier).

CREATE TABLE IF NOT EXISTS public.ent_apprentissage_signature_titulaire (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    contrat_id UUID NOT NULL,
    personne_id UUID NOT NULL,
    mode TEXT NOT NULL CHECK (mode IN ('compte', 'papier')),
    signe_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    enregistre_par_user_id UUID NOT NULL,
    CONSTRAINT ent_apprentissage_signature_uq UNIQUE (etablissement_id, contrat_id, personne_id),
    CONSTRAINT ent_apprentissage_signature_contrat_fk FOREIGN KEY (etablissement_id, contrat_id)
        REFERENCES public.ent_apprentissage_contrat (etablissement_id, id) ON DELETE RESTRICT
);

CREATE TABLE IF NOT EXISTS public.ent_apprentissage_accompagnement (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    contrat_id UUID NOT NULL,
    ouvert_le DATE NOT NULL,
    echeance DATE NOT NULL,
    suivi TEXT CHECK (suivi IS NULL OR char_length(suivi) <= 2000),
    clos_le DATE,
    modifie_par_user_id UUID NOT NULL,
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_apprentissage_accompagnement_uq UNIQUE (etablissement_id, contrat_id),
    CONSTRAINT ent_apprentissage_accompagnement_clos_chk CHECK (clos_le IS NULL OR suivi IS NOT NULL),
    CONSTRAINT ent_apprentissage_accompagnement_contrat_fk FOREIGN KEY (etablissement_id, contrat_id)
        REFERENCES public.ent_apprentissage_contrat (etablissement_id, id) ON DELETE RESTRICT
);

SELECT ent_rls_poser(ARRAY['ent_apprentissage_signature_titulaire', 'ent_apprentissage_accompagnement']);
