-- Socle 4, lot A7 (§8.10) : demandes de changement déposées par un responsable (adresse, contact d'urgence, personne
-- autorisée à venir chercher l'enfant, responsables, situation, assurance). RIEN n'est appliqué sans la décision d'un
-- membre du personnel. Une famille ne relit que ses propres demandes (le filtre par auteur est tenu par le service).
-- Additive et rejouable.

CREATE TABLE IF NOT EXISTS public.ent_dossier_proposition (
    id                  UUID PRIMARY KEY,
    etablissement_id    UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    eleve_id            UUID NOT NULL,
    depose_par_user_id  UUID NOT NULL,
    personne_id         UUID NOT NULL,
    cible               TEXT NOT NULL CHECK (cible IN ('adresse', 'contact_urgence', 'remise', 'responsable', 'situation', 'assurance')),
    champs              JSONB NOT NULL,
    statut              TEXT NOT NULL DEFAULT 'en_attente' CHECK (statut IN ('en_attente', 'acceptee', 'refusee', 'retiree')),
    decision_motif      TEXT CHECK (decision_motif IS NULL OR char_length(decision_motif) <= 300),
    decide_par          UUID,
    decide_le           TIMESTAMPTZ,
    cree_le             TIMESTAMPTZ NOT NULL DEFAULT now(),
    FOREIGN KEY (etablissement_id, eleve_id) REFERENCES public.ent_eleve (etablissement_id, id),
    FOREIGN KEY (etablissement_id, personne_id) REFERENCES public.ent_personne (etablissement_id, id)
);

CREATE INDEX IF NOT EXISTS ent_dossier_proposition_file_idx
    ON public.ent_dossier_proposition (etablissement_id, statut, cree_le);
CREATE INDEX IF NOT EXISTS ent_dossier_proposition_auteur_idx
    ON public.ent_dossier_proposition (etablissement_id, depose_par_user_id, cree_le DESC);

SELECT public.ent_rls_poser(ARRAY['ent_dossier_proposition']);
