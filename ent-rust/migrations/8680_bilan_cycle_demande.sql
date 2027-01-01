-- Socle 22, CMP-248 : demande d'un positionnement ou d'un avis ciblé à un collègue (élève, composante, échéance).
CREATE TABLE IF NOT EXISTS public.ent_bilan_cycle_demande (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    eleve_id UUID NOT NULL,
    composante TEXT NOT NULL CHECK (char_length(composante) BETWEEN 1 AND 20),
    destinataire_user_id UUID NOT NULL,
    demandeur_user_id UUID NOT NULL,
    echeance DATE NOT NULL,
    repondue_le TIMESTAMPTZ,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_bilan_cycle_demande_uq UNIQUE (etablissement_id, eleve_id, composante, destinataire_user_id),
    CONSTRAINT ent_bilan_cycle_demande_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id) ON DELETE CASCADE
);
SELECT ent_rls_poser(ARRAY['ent_bilan_cycle_demande']);
