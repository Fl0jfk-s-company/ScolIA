-- 7341 — Socle 39, lot ST9 : mobilité internationale (`39_STAGES.md` §13.6, STG-311). Organisme étranger (sans SIRET,
-- identifiant national), pièces exigées avant le départ, contacts d'urgence. La liste de ce qui manque est calculée
-- par une seule fonction, lue par l'écran et par l'appel. Additive, rejouable, sans JSON.

DO $$
BEGIN
    IF NOT EXISTS (SELECT 1 FROM information_schema.columns
                    WHERE table_schema = 'public' AND table_name = 'ent_entreprise' AND column_name = 'identifiant_national') THEN
        ALTER TABLE public.ent_entreprise
            ADD COLUMN identifiant_national TEXT
                CHECK (identifiant_national IS NULL OR char_length(btrim(identifiant_national)) BETWEEN 1 AND 60),
            ADD COLUMN identifiant_type TEXT
                CHECK (identifiant_type IS NULL OR char_length(btrim(identifiant_type)) BETWEEN 1 AND 60);
    END IF;
END
$$;

CREATE TABLE IF NOT EXISTS public.ent_stage_mobilite (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    stage_id UUID NOT NULL,
    pays TEXT NOT NULL CHECK (pays ~ '^[A-Z]{2}$' AND pays <> 'FR'),
    convention_langue TEXT CHECK (convention_langue IS NULL OR convention_langue ~ '^[a-z]{2}$'),
    depart_le DATE,
    depart_par UUID,
    retiree_le TIMESTAMPTZ,
    retiree_par UUID,
    retrait_motif TEXT CHECK (retrait_motif IS NULL OR char_length(retrait_motif) <= 500),
    cree_par UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_stage_mobilite_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_stage_mobilite_stage_uq UNIQUE (etablissement_id, stage_id),
    CONSTRAINT ent_stage_mobilite_stage_fk FOREIGN KEY (etablissement_id, stage_id)
        REFERENCES public.ent_stage (etablissement_id, id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS public.ent_stage_mobilite_piece (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    stage_id UUID NOT NULL,
    code TEXT NOT NULL CHECK (code IN ('ast', 'assurance_rapatriement', 'assurance_rc', 'ariane', 'convention_bilingue')),
    etat TEXT NOT NULL CHECK (etat IN ('manquante', 'recue', 'verifiee', 'sans_objet')),
    reference TEXT CHECK (reference IS NULL OR char_length(reference) <= 120),
    valide_jusqu_au DATE,
    motif TEXT CHECK (motif IS NULL OR char_length(motif) <= 500),
    maj_par UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_stage_mobilite_piece_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_stage_mobilite_piece_uq UNIQUE (etablissement_id, stage_id, code),
    CONSTRAINT ent_stage_mobilite_piece_sans_objet_chk CHECK (etat <> 'sans_objet' OR (code = 'ariane' AND motif IS NOT NULL)),
    CONSTRAINT ent_stage_mobilite_piece_stage_fk FOREIGN KEY (etablissement_id, stage_id)
        REFERENCES public.ent_stage (etablissement_id, id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS public.ent_stage_contact_urgence (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    stage_id UUID NOT NULL,
    ordre SMALLINT NOT NULL CHECK (ordre BETWEEN 0 AND 4),
    nom TEXT NOT NULL CHECK (char_length(btrim(nom)) BETWEEN 1 AND 120),
    lien TEXT NOT NULL CHECK (char_length(btrim(lien)) BETWEEN 1 AND 60),
    telephone TEXT NOT NULL CHECK (char_length(btrim(telephone)) BETWEEN 4 AND 30),
    email TEXT CHECK (email IS NULL OR char_length(email) <= 200),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_stage_contact_urgence_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_stage_contact_urgence_stage_fk FOREIGN KEY (etablissement_id, stage_id)
        REFERENCES public.ent_stage (etablissement_id, id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS ent_stage_contact_urgence_stage_idx
    ON public.ent_stage_contact_urgence (etablissement_id, stage_id, ordre);

-- Ce qui manque avant le départ d'un stage en mobilité (aucune ligne : rien ne manque, ou pas de mobilité).
-- Exigés : assurance rapatriement, responsabilité civile, inscription Ariane, autorisation de sortie du territoire si
-- l'élève est mineur au départ (ou de naissance inconnue), version bilingue si une seconde langue est choisie, et un
-- contact d'urgence. Une pièce compte si elle est vérifiée et encore valable à la fin du stage.
CREATE OR REPLACE FUNCTION ent_stage_mobilite_manquants(p_etab UUID, p_stage UUID)
RETURNS TABLE (code TEXT) LANGUAGE sql STABLE SET search_path = pg_catalog, public, pg_temp AS $$
    WITH m AS (
        SELECT s.id AS stage_id, s.du, s.au, e.date_naissance, mo.convention_langue
          FROM public.ent_stage_mobilite mo
          JOIN public.ent_stage s ON s.etablissement_id = mo.etablissement_id AND s.id = mo.stage_id
          JOIN public.ent_eleve e ON e.etablissement_id = s.etablissement_id AND e.id = s.eleve_id
         WHERE mo.etablissement_id = p_etab AND mo.stage_id = p_stage AND mo.retiree_le IS NULL
    ),
    exigees AS (
        SELECT x.piece, m.stage_id, m.au
          FROM m CROSS JOIN (VALUES ('assurance_rapatriement'), ('assurance_rc'), ('ariane')) AS x(piece)
        UNION ALL
        SELECT 'ast', m.stage_id, m.au FROM m
         WHERE m.date_naissance IS NULL OR m.du IS NULL OR (m.date_naissance + INTERVAL '18 years')::date > m.du
        UNION ALL
        SELECT 'convention_bilingue', m.stage_id, m.au FROM m WHERE m.convention_langue IS NOT NULL
    )
    SELECT x.piece FROM exigees x
     WHERE NOT EXISTS (
        SELECT 1 FROM public.ent_stage_mobilite_piece p
         WHERE p.etablissement_id = p_etab AND p.stage_id = x.stage_id AND p.code = x.piece
           AND (p.etat = 'sans_objet'
                OR (p.etat = 'verifiee' AND (p.valide_jusqu_au IS NULL OR x.au IS NULL OR p.valide_jusqu_au >= x.au))))
    UNION ALL
    SELECT 'contact_urgence' FROM m
     WHERE NOT EXISTS (SELECT 1 FROM ent_stage_contact_urgence c
                        WHERE c.etablissement_id = p_etab AND c.stage_id = m.stage_id)
$$;

SELECT ent_rls_poser(ARRAY['ent_stage_mobilite', 'ent_stage_mobilite_piece', 'ent_stage_contact_urgence']);
