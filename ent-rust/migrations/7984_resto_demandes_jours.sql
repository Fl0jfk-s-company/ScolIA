-- Socle 40, RES-122 : la famille demande un changement de jours de repas, la restauration décide.
CREATE TABLE IF NOT EXISTS public.ent_repas_demande_jours (
    id                UUID PRIMARY KEY,
    etablissement_id  UUID NOT NULL,
    eleve_id          UUID NOT NULL,
    activite_id       UUID NOT NULL,
    lun BOOLEAN NOT NULL, mar BOOLEAN NOT NULL, mer BOOLEAN NOT NULL, jeu BOOLEAN NOT NULL,
    ven BOOLEAN NOT NULL, sam BOOLEAN NOT NULL, dim BOOLEAN NOT NULL,
    a_partir_de       DATE NOT NULL,
    statut            TEXT NOT NULL DEFAULT 'en_attente',
    demandee_par      UUID NOT NULL,
    demandee_le       TIMESTAMPTZ NOT NULL DEFAULT now(),
    decidee_par       UUID,
    decidee_le        TIMESTAMPTZ,
    CONSTRAINT ent_repas_demande_jours_statut_chk CHECK (statut IN ('en_attente', 'acceptee', 'refusee', 'remplacee')),
    CONSTRAINT ent_repas_demande_jours_eleve_fkey
        FOREIGN KEY (etablissement_id, eleve_id) REFERENCES public.ent_eleve (etablissement_id, id),
    CONSTRAINT ent_repas_demande_jours_activite_fkey
        FOREIGN KEY (etablissement_id, activite_id) REFERENCES public.ent_repas_activite (etablissement_id, id)
);
CREATE UNIQUE INDEX IF NOT EXISTS ent_repas_demande_jours_une_en_attente
    ON public.ent_repas_demande_jours (etablissement_id, eleve_id, activite_id) WHERE statut = 'en_attente';

SELECT ent_rls_poser(ARRAY['ent_repas_demande_jours']);
