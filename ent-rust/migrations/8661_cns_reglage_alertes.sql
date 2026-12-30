-- Socle 23, B2 : les seuils des signaux du dossier de conseil (EVA-209), réglables par établissement. Sans ligne,
-- les seuils par défaut s'appliquent (moyenne < 10, baisse ≥ 2, 2 matières < 8, 4 demi-journées non justifiées).
CREATE TABLE IF NOT EXISTS public.cns_reglage_alertes (
    etablissement_id UUID PRIMARY KEY CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    moyenne_sous NUMERIC(4,2) NOT NULL CHECK (moyenne_sous BETWEEN 0 AND 20),
    baisse NUMERIC(4,2) NOT NULL CHECK (baisse BETWEEN 0 AND 20),
    matiere_sous NUMERIC(4,2) NOT NULL CHECK (matiere_sous BETWEEN 0 AND 20),
    nb_matieres SMALLINT NOT NULL CHECK (nb_matieres BETWEEN 0 AND 30),
    absences_nj SMALLINT NOT NULL CHECK (absences_nj BETWEEN 0 AND 200),
    modifie_par UUID,
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now()
);
SELECT ent_rls_poser(ARRAY['cns_reglage_alertes']);
