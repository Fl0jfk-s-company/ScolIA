-- Fiche 43, R-PS36 (PSC-242) : une annonce de la famille (absence, départ anticipé) est une information affichée avec
-- son auteur ; l'élève reste attendu jusqu'au départ marqué par un adulte. Rejouable et additive.
CREATE TABLE IF NOT EXISTS ent_per_annonce (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    seance_id UUID NOT NULL,
    eleve_id UUID NOT NULL,
    nature TEXT NOT NULL CHECK (nature IN ('absence', 'depart')),
    heure TIME,
    avec TEXT CHECK (avec IS NULL OR char_length(avec) <= 120),
    annonce_par_user_id UUID NOT NULL,
    annonce_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    annulee_le TIMESTAMPTZ
);
CREATE UNIQUE INDEX IF NOT EXISTS ent_per_annonce_active_uidx
    ON ent_per_annonce (etablissement_id, seance_id, eleve_id, nature) WHERE annulee_le IS NULL;
SELECT ent_rls_poser(ARRAY['ent_per_annonce']);
