-- STR-38 : fusion de deux matières en doublon, défaisable pendant 30 jours.
-- Chaque ligne déplacée est notée (table, colonne, clé) pour pouvoir la rendre à l'ancienne matière.
CREATE TABLE IF NOT EXISTS ent_matiere_fusion (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    source_id UUID NOT NULL REFERENCES ent_matiere (id),
    cible_id UUID NOT NULL REFERENCES ent_matiere (id),
    par UUID NOT NULL,
    fait_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    annulee_le TIMESTAMPTZ,
    annulee_par UUID,
    CHECK (source_id <> cible_id)
);
CREATE INDEX IF NOT EXISTS ent_matiere_fusion_etab_idx ON ent_matiere_fusion (etablissement_id, fait_le DESC);

CREATE TABLE IF NOT EXISTS ent_matiere_fusion_ligne (
    fusion_id UUID NOT NULL REFERENCES ent_matiere_fusion (id) ON DELETE CASCADE,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    table_nom TEXT NOT NULL,
    colonne TEXT NOT NULL,
    cle TEXT NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (fusion_id, table_nom, colonne, cle)
);

SELECT public.ent_rls_poser(ARRAY['ent_matiere_fusion', 'ent_matiere_fusion_ligne']);
