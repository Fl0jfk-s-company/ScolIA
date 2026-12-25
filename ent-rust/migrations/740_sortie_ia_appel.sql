-- 740 — Socle 42, lot V12a : journal des appels IA du module voyages (conception 42 §18, R-SV34).
-- Chaque préparation de contexte pour une capacité IA laisse une ligne en ajout seul : capacité, sortie, auteur, taille du contexte,
-- issue. Jamais le contenu transmis ni un nom. Un échec ou l'absence de fournisseur n'arrête rien. Additive. RLS posée.

CREATE TABLE IF NOT EXISTS ent_sortie_ia_appel (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    sortie_id UUID,
    capacite TEXT NOT NULL CHECK (capacite IN (
        'prochaine_etape', 'rediger_circulaire', 'proposer_rattachement', 'lire_devis', 'preremplir_budget',
        'rediger_publication', 'brouillon_relance', 'creer_brouillon')),
    nb_caracteres INTEGER NOT NULL CHECK (nb_caracteres >= 0),
    issue TEXT NOT NULL CHECK (issue IN ('contexte_prepare', 'proposition_retenue', 'proposition_rejetee')),
    fait_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    fait_par_user_id UUID NOT NULL,
    CONSTRAINT ent_sortie_ia_appel_sortie_fk FOREIGN KEY (etablissement_id, sortie_id)
        REFERENCES ent_sortie (etablissement_id, id)
);

DROP TRIGGER IF EXISTS ent_sortie_ia_appel_immuable ON ent_sortie_ia_appel;
CREATE TRIGGER ent_sortie_ia_appel_immuable
    BEFORE UPDATE OR DELETE ON ent_sortie_ia_appel
    FOR EACH ROW EXECUTE FUNCTION ent_sortie_ajout_seul();

SELECT ent_rls_poser(ARRAY['ent_sortie_ia_appel']);
