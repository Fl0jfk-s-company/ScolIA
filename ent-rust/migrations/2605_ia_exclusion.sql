-- 2605 — Socle 30 (assistant IA), lot CH4b : marque « hors IA » d'un élève (R-CH31, AST-242).
--
-- Une famille (ou l'élève majeur) demande qu'aucune donnée de l'élève ne soit traitée par l'assistant. La marque vaut pour **tous** les
-- profils, personnel compris : la construction du contexte écarte l'élève de toute fiche envoyée à un modèle. La lecture déterministe
-- (listes, fiches) n'est pas touchée : l'élève y apparaît, simplement non traité par l'assistant.
-- Une marque est posée puis levée (jamais effacée) : une seule marque ouverte par élève, l'historique reste.
-- Aucune colonne JSON, aucun tableau, aucun BYTEA. Additive ; fin de tableau (règle 38).

CREATE TABLE IF NOT EXISTS public.ent_ia_exclusion (
    id                 UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    etablissement_id   UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    eleve_id           UUID NOT NULL,
    posee_le           TIMESTAMPTZ NOT NULL DEFAULT now(),
    posee_par_user_id  UUID NOT NULL,
    demandee_par       TEXT NOT NULL,
    levee_le           TIMESTAMPTZ,
    levee_par_user_id  UUID,
    created_at         TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_ia_exclusion_demandee_chk CHECK (demandee_par IN ('responsable', 'eleve_majeur', 'etablissement')),
    -- La date et la personne de la levée vont ensemble, et la levée ne précède pas la pose.
    CONSTRAINT ent_ia_exclusion_levee_chk CHECK ((levee_le IS NULL) = (levee_par_user_id IS NULL)),
    CONSTRAINT ent_ia_exclusion_ordre_chk CHECK (levee_le IS NULL OR levee_le >= posee_le),
    CONSTRAINT ent_ia_exclusion_etab_id_uniq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_ia_exclusion_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id) ON DELETE RESTRICT
);
-- Une seule marque ouverte par élève.
CREATE UNIQUE INDEX IF NOT EXISTS ent_ia_exclusion_ouverte_uniq
    ON public.ent_ia_exclusion (etablissement_id, eleve_id) WHERE levee_le IS NULL;

SELECT ent_rls_poser(ARRAY['ent_ia_exclusion']);
