-- 2549 — Socle 27, palier G6b : sortie d'un élève (RGP-171 à RGP-174, RGP-176 ; §8.6 point 2, CL27-05).
-- Migration additive, sans JSON ni tableau. La table ne porte que l'identifiant de l'élève et des dates :
-- les actions elles-mêmes (prévenir la famille, couper les diffusions, désactiver le compte) sont exécutées par
-- les socles propriétaires derrière des ports ; chaque étape garde sa date de réalisation, ce qui rend la passe
-- idempotente et reprenable après une panne d'un seul des producteurs.

CREATE TABLE IF NOT EXISTS cons_sortie (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    eleve_id UUID NOT NULL,
    sortie_le DATE NOT NULL,
    -- Date à laquelle l'accès de la famille et le compte de l'élève se ferment (S-545, paramétrable).
    acces_ferme_le DATE NOT NULL,
    etat TEXT NOT NULL DEFAULT 'prevue' CHECK (etat IN ('prevue', 'appliquee', 'reintegre')),
    famille_prevenue_le TIMESTAMPTZ,
    diffusions_coupees_le TIMESTAMPTZ,
    compte_desactive_le TIMESTAMPTZ,
    reintegre_le TIMESTAMPTZ,
    reintegre_par_compte_id UUID REFERENCES ent_user (id),
    reintegre_motif TEXT CHECK (reintegre_motif IS NULL OR length(btrim(reintegre_motif)) BETWEEN 3 AND 500),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT cons_sortie_dates CHECK (acces_ferme_le >= sortie_le),
    CONSTRAINT cons_sortie_reintegration_coherente CHECK (
        (etat = 'reintegre') = (reintegre_le IS NOT NULL)
        AND (reintegre_le IS NULL) = (reintegre_par_compte_id IS NULL)
        AND (reintegre_le IS NULL) = (reintegre_motif IS NULL)),
    CONSTRAINT cons_sortie_appliquee_complete CHECK (
        etat <> 'appliquee'
        OR (famille_prevenue_le IS NOT NULL AND diffusions_coupees_le IS NOT NULL AND compte_desactive_le IS NOT NULL))
);
-- Une seule sortie non réintégrée par élève ; une réintégration puis une nouvelle sortie sont possibles.
CREATE UNIQUE INDEX IF NOT EXISTS cons_sortie_ouverte_uq
    ON cons_sortie (etablissement_id, eleve_id) WHERE etat <> 'reintegre';
CREATE INDEX IF NOT EXISTS cons_sortie_a_traiter_idx
    ON cons_sortie (etablissement_id, sortie_le) WHERE etat = 'prevue';

SELECT ent_rls_poser(ARRAY['cons_sortie']);
