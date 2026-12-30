-- Socle 9 : décisions sur les élèves absents d'un fichier complet (ITP-29) et nouveaux types d'export au registre
-- (effectifs datés, registre des élèves, dossier de transfert : ITP-59, 60, 61, 125). Additive et rejouable.

CREATE TABLE IF NOT EXISTS public.ent_ech_disparu (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    eleve_id UUID NOT NULL,
    lot_id UUID NOT NULL,
    -- `maintenu` : toujours scolarisé (ne plus le signaler) ; `a_sortir` : la sortie reste à enregistrer sur la fiche.
    decision TEXT NOT NULL CHECK (decision IN ('maintenu', 'a_sortir')),
    motif TEXT NOT NULL CHECK (length(btrim(motif)) BETWEEN 3 AND 300),
    decide_par UUID NOT NULL,
    decide_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_ech_disparu_uq UNIQUE (etablissement_id, lot_id, eleve_id)
);
CREATE INDEX IF NOT EXISTS ent_ech_disparu_eleve_idx ON public.ent_ech_disparu (etablissement_id, eleve_id, decide_le DESC);
SELECT public.ent_rls_poser(ARRAY['ent_ech_disparu']);

ALTER TABLE ent_ech_export DROP CONSTRAINT IF EXISTS ent_ech_export_type_export_check;
ALTER TABLE ent_ech_export ADD CONSTRAINT ent_ech_export_type_export_check
    CHECK (type_export IN ('lsl', 'lsun', 'notanet', 'parcoursup', 'onde', 'oneroster', 'sds', 'apple', 'reversibilite',
                           'dossier', 'effectifs', 'registre_eleves', 'transfert'));
