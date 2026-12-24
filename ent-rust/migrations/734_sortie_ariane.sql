-- 734 — Socle 42, lot V9a : déclaration Ariane d'un voyage à l'étranger (VOY-125, R-SV10, §8.2).
-- Obligatoire avant `prete` pour toute sortie à l'étranger : date, référence (justificatif) et auteur. Historique en ajout seul :
-- la plus récente ligne fait foi (« declaree » ou « retiree »). Aucune donnée d'élève. Additive. RLS posée.

CREATE TABLE IF NOT EXISTS ent_sortie_ariane (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    sortie_id UUID NOT NULL,
    action TEXT NOT NULL CHECK (action IN ('declaree', 'retiree')),
    declaree_le DATE,
    reference TEXT CHECK (reference IS NULL OR length(btrim(reference)) BETWEEN 1 AND 80),
    motif TEXT CHECK (motif IS NULL OR length(btrim(motif)) BETWEEN 1 AND 500),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    cree_par_user_id UUID NOT NULL,
    CONSTRAINT ent_sortie_ariane_chk CHECK ((action = 'declaree') = (declaree_le IS NOT NULL)),
    CONSTRAINT ent_sortie_ariane_sortie_fk FOREIGN KEY (etablissement_id, sortie_id)
        REFERENCES ent_sortie (etablissement_id, id)
);
CREATE INDEX IF NOT EXISTS ent_sortie_ariane_sortie_idx
    ON ent_sortie_ariane (etablissement_id, sortie_id, cree_le DESC);

DROP TRIGGER IF EXISTS ent_sortie_ariane_immuable ON ent_sortie_ariane;
CREATE TRIGGER ent_sortie_ariane_immuable
    BEFORE UPDATE OR DELETE ON ent_sortie_ariane
    FOR EACH ROW EXECUTE FUNCTION ent_sortie_ajout_seul();

SELECT ent_rls_poser(ARRAY['ent_sortie_ariane']);
