-- 2387 — Socle 19, lot AG5 (tranche 2) : liste d'attente des campagnes (AGD-207, AGD-208).
-- Une famille s'inscrit chez un hôte dont les créneaux sont complets ; quand une place se libère (annulation),
-- elle est PROPOSÉE au premier de la liste, qui a un délai pour l'accepter (12 h par défaut, borne
-- `propose_jusqua`) ; passé ce délai la proposition expire et la place passe au suivant. Rejouable.

CREATE TABLE IF NOT EXISTS ent_agenda_campagne_attente (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    campagne_id UUID NOT NULL,
    hote_id UUID NOT NULL,
    eleve_id UUID NOT NULL,
    user_id UUID NOT NULL,
    statut TEXT NOT NULL DEFAULT 'attente' CHECK (statut IN ('attente', 'propose', 'servie', 'expiree', 'retiree')),
    creneau_id UUID,
    propose_jusqua TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_agenda_campagne_attente_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_agenda_campagne_attente_hote_fk FOREIGN KEY (etablissement_id, hote_id)
        REFERENCES ent_agenda_campagne_hote (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_agenda_campagne_attente_campagne_fk FOREIGN KEY (etablissement_id, campagne_id)
        REFERENCES ent_agenda_campagne (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_agenda_campagne_attente_creneau_fk FOREIGN KEY (etablissement_id, creneau_id)
        REFERENCES ent_agenda_campagne_creneau (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_agenda_campagne_attente_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES ent_eleve (etablissement_id, id) ON DELETE CASCADE,
    CONSTRAINT ent_agenda_campagne_attente_propose_chk CHECK (
        (statut = 'propose') = (creneau_id IS NOT NULL AND propose_jusqua IS NOT NULL))
);
-- Une seule inscription active par hôte et par enfant.
CREATE UNIQUE INDEX IF NOT EXISTS ent_agenda_campagne_attente_actif_uq
    ON ent_agenda_campagne_attente (etablissement_id, hote_id, eleve_id)
    WHERE statut IN ('attente', 'propose');
CREATE INDEX IF NOT EXISTS ent_agenda_campagne_attente_file_idx
    ON ent_agenda_campagne_attente (etablissement_id, hote_id, statut, created_at);

SELECT ent_rls_poser(ARRAY['ent_agenda_campagne_attente']);
