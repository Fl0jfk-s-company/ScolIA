-- 7494 — Socle 44, lots RM10 et RM12 : déclaration CFC (période de 4 semaines, compléments des enseignants, tranche)
-- et journal des consultations sensibles du socle. Aucune donnée d'élève. Additive et rejouable. RLS posée.

CREATE TABLE IF NOT EXISTS public.ent_materiel_pilotage_cfc_reglage (
    etablissement_id UUID PRIMARY KEY CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    -- Tranche souscrite, en pages par élève et par an (S-4415).
    tranche_pages SMALLINT NOT NULL DEFAULT 100 CHECK (tranche_pages IN (100, 180)),
    modifie_par_user_id UUID NOT NULL,
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE IF NOT EXISTS public.ent_materiel_pilotage_cfc_periode (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    du DATE NOT NULL,
    au DATE NOT NULL,
    effectif_declare INTEGER NOT NULL CHECK (effectif_declare BETWEEN 1 AND 20000),
    cree_par_user_id UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_materiel_pilotage_cfc_periode_dates_chk CHECK (au = du + 27),
    CONSTRAINT ent_materiel_pilotage_cfc_periode_uq UNIQUE (etablissement_id, id)
);

-- Copies faites hors des demandes de ScolIA, ajoutées par l'enseignant (références de l'œuvre, jamais le contenu).
CREATE TABLE IF NOT EXISTS public.ent_materiel_pilotage_cfc_ligne (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    periode_id UUID NOT NULL,
    saisie_par_user_id UUID NOT NULL,
    genre TEXT NOT NULL CHECK (genre IN ('livre', 'revue')),
    titre TEXT NOT NULL CHECK (char_length(btrim(titre)) BETWEEN 1 AND 200),
    auteur TEXT CHECK (auteur IS NULL OR char_length(auteur) <= 120),
    editeur TEXT CHECK (editeur IS NULL OR char_length(editeur) <= 120),
    pages_copiees INTEGER NOT NULL CHECK (pages_copiees BETWEEN 1 AND 5000),
    exemplaires INTEGER NOT NULL CHECK (exemplaires BETWEEN 1 AND 5000),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_materiel_pilotage_cfc_ligne_periode_fk FOREIGN KEY (etablissement_id, periode_id)
        REFERENCES public.ent_materiel_pilotage_cfc_periode (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_materiel_pilotage_cfc_ligne_idx
    ON public.ent_materiel_pilotage_cfc_ligne (etablissement_id, periode_id, saisie_par_user_id);

CREATE TABLE IF NOT EXISTS public.ent_materiel_pilotage_consultation (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    par_user_id UUID NOT NULL,
    objet TEXT NOT NULL CHECK (objet IN ('donnees_personne', 'cles_tableau', 'dgi', 'purge')),
    sujet_id UUID,
    detail TEXT CHECK (detail IS NULL OR char_length(detail) <= 200),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX IF NOT EXISTS ent_materiel_pilotage_consultation_idx
    ON public.ent_materiel_pilotage_consultation (etablissement_id, cree_le DESC);
DROP TRIGGER IF EXISTS ent_materiel_pilotage_consultation_immuable ON public.ent_materiel_pilotage_consultation;
CREATE TRIGGER ent_materiel_pilotage_consultation_immuable BEFORE UPDATE OR DELETE ON public.ent_materiel_pilotage_consultation
    FOR EACH ROW EXECUTE FUNCTION public.ent_sortie_ajout_seul();

SELECT ent_rls_poser(ARRAY['ent_materiel_pilotage_cfc_reglage', 'ent_materiel_pilotage_cfc_periode',
    'ent_materiel_pilotage_cfc_ligne', 'ent_materiel_pilotage_consultation']);
