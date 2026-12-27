-- 7414 — Socle 42, lot V8b (suite) : historique en ajout seul du réglage « contrôle FIJAIS exigé ».
-- Chaque changement du réglage (arrêt comme rétablissement) laisse une ligne : qui, quand, valeur avant et après. Aucun nom de
-- personne contrôlée, aucune donnée de sortie. Additive et rejouable ; RLS posée.

CREATE TABLE IF NOT EXISTS ent_sortie_fijais_reglage_histo (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    exige_avant BOOLEAN NOT NULL,
    exige_apres BOOLEAN NOT NULL CHECK (exige_apres <> exige_avant),
    fait_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    fait_par_user_id UUID NOT NULL
);
CREATE INDEX IF NOT EXISTS ent_sortie_fijais_reglage_histo_etab_idx
    ON ent_sortie_fijais_reglage_histo (etablissement_id, fait_le DESC);
DROP TRIGGER IF EXISTS ent_sortie_fijais_reglage_histo_immuable ON ent_sortie_fijais_reglage_histo;
CREATE TRIGGER ent_sortie_fijais_reglage_histo_immuable
    BEFORE UPDATE OR DELETE ON ent_sortie_fijais_reglage_histo
    FOR EACH ROW EXECUTE FUNCTION ent_sortie_ajout_seul();

SELECT ent_rls_poser(ARRAY['ent_sortie_fijais_reglage_histo']);
