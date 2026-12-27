-- 7326 — Socle 39, lot ST3 : dossier d'accident (STG-261, §5.6). Échéance de 48 h hors dimanches et jours fériés.
-- « organisme » : l'organisme déclare et adresse copie ; « etablissement » : déclaration d'accident scolaire.
-- Aucune donnée médicale, aucun texte libre : des dates, un lieu codé, la réception de la pièce.

CREATE TABLE IF NOT EXISTS public.ent_stage_accident (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    stage_id UUID NOT NULL,
    survenu_le DATE NOT NULL,
    connu_le DATE NOT NULL,
    lieu TEXT NOT NULL CHECK (lieu IN ('organisme', 'trajet', 'autre')),
    circuit TEXT NOT NULL CHECK (circuit IN ('organisme', 'etablissement')),
    echeance DATE NOT NULL,
    piece_recue_le DATE,
    ouvert_par UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_stage_accident_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_stage_accident_jour_uq UNIQUE (etablissement_id, stage_id, survenu_le, lieu),
    CONSTRAINT ent_stage_accident_dates_chk CHECK (connu_le >= survenu_le AND echeance > connu_le),
    CONSTRAINT ent_stage_accident_stage_fk FOREIGN KEY (etablissement_id, stage_id)
        REFERENCES public.ent_stage (etablissement_id, id) ON DELETE CASCADE
);

SELECT ent_rls_poser(ARRAY['ent_stage_accident']);
