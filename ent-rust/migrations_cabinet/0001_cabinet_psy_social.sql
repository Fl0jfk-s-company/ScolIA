-- Cabinet de suivi (socle 36, lot SO8) : **base séparée**, périmètre HDS, série de migrations propre (jamais jouée sur la base
-- principale ; `migrate.rs` ne la lit pas). Niveau 2 : exige l'attestation HDS et DPO (`ent_sui_niveau`, niveau n2, côté base principale).
-- Contenu clinique et social : notes, bilans, comptes rendus, pièces. Textes **chiffrés par l'application** (clés « psy » et « social »,
-- distinctes de celles de la base principale) ; la base ne voit que du texte opaque. Ajout seul : corriger = ajouter une version qui
-- remplace la précédente. Aucun JSON, tableau ni BYTEA. RLS stricte : sans établissement posé, rien n'est visible.
-- Les élèves sont désignés par une référence opaque (`eleve_ref`) : aucune clé étrangère vers la base principale.
-- Additive et rejouable.

CREATE OR REPLACE FUNCTION public.cab_etablissement() RETURNS uuid
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT NULLIF(current_setting('app.etablissement_id', true), '')::uuid
$$;

-- Ajout seul, y compris TRUNCATE.
CREATE OR REPLACE FUNCTION public.cab_trg_ajout_seul() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp AS $$
BEGIN
    RAISE EXCEPTION '% : ajout seul (corriger = ajouter une version)', TG_TABLE_NAME USING ERRCODE = '23514';
END $$;

-- Pose RLS stricte + ajout seul sur une liste de tables.
CREATE OR REPLACE FUNCTION public.cab_poser(tables text[]) RETURNS void
LANGUAGE plpgsql AS $$
DECLARE t text;
BEGIN
    FOREACH t IN ARRAY tables LOOP
        EXECUTE format('ALTER TABLE %I ENABLE ROW LEVEL SECURITY', t);
        EXECUTE format('ALTER TABLE %I FORCE ROW LEVEL SECURITY', t);
        EXECUTE format('DROP POLICY IF EXISTS cab_etablissement ON %I', t);
        EXECUTE format('CREATE POLICY cab_etablissement ON %I FOR ALL USING (etablissement_id = (SELECT cab_etablissement())) WITH CHECK (etablissement_id = (SELECT cab_etablissement()))', t);
        EXECUTE format('DROP TRIGGER IF EXISTS %I ON %I', t || '_ajout_seul', t);
        EXECUTE format('CREATE TRIGGER %I BEFORE UPDATE OR DELETE ON %I FOR EACH ROW EXECUTE FUNCTION cab_trg_ajout_seul()', t || '_ajout_seul', t);
        EXECUTE format('DROP TRIGGER IF EXISTS %I ON %I', t || '_truncate', t);
        EXECUTE format('CREATE TRIGGER %I BEFORE TRUNCATE ON %I FOR EACH STATEMENT EXECUTE FUNCTION cab_trg_ajout_seul()', t || '_truncate', t);
    END LOOP;
END $$;

-- ── Cabinet du psychologue ─────────────────────────────────────────────────────────────────────
CREATE TABLE IF NOT EXISTS public.cab_psy_note (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    eleve_ref UUID NOT NULL,
    auteur_ref UUID NOT NULL,
    entretien_ref UUID,
    remplace_id UUID REFERENCES public.cab_psy_note (id) ON DELETE RESTRICT,
    texte_chiffre TEXT NOT NULL CHECK (char_length(texte_chiffre) > 0),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT cab_psy_note_etab_id_uq UNIQUE (etablissement_id, id)
);
CREATE INDEX IF NOT EXISTS cab_psy_note_eleve_idx ON public.cab_psy_note (etablissement_id, eleve_ref, cree_le);

CREATE TABLE IF NOT EXISTS public.cab_psy_bilan (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    eleve_ref UUID NOT NULL,
    auteur_ref UUID NOT NULL,
    consentement_ref UUID NOT NULL,
    remplace_id UUID REFERENCES public.cab_psy_bilan (id) ON DELETE RESTRICT,
    texte_chiffre TEXT NOT NULL CHECK (char_length(texte_chiffre) > 0),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT cab_psy_bilan_etab_id_uq UNIQUE (etablissement_id, id)
);
CREATE INDEX IF NOT EXISTS cab_psy_bilan_eleve_idx ON public.cab_psy_bilan (etablissement_id, eleve_ref, cree_le);

CREATE TABLE IF NOT EXISTS public.cab_psy_piece (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    eleve_ref UUID NOT NULL,
    auteur_ref UUID NOT NULL,
    objet_ref UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT cab_psy_piece_etab_id_uq UNIQUE (etablissement_id, id)
);

CREATE TABLE IF NOT EXISTS public.cab_psy_acces (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    acteur_ref UUID NOT NULL,
    categorie TEXT NOT NULL CHECK (char_length(categorie) BETWEEN 1 AND 60),
    objet_ref UUID,
    le TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX IF NOT EXISTS cab_psy_acces_idx ON public.cab_psy_acces (etablissement_id, le);

-- ── Cabinet de l'assistante sociale ────────────────────────────────────────────────────────────
CREATE TABLE IF NOT EXISTS public.cab_soc_note (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    eleve_ref UUID NOT NULL,
    auteur_ref UUID NOT NULL,
    entretien_ref UUID,
    remplace_id UUID REFERENCES public.cab_soc_note (id) ON DELETE RESTRICT,
    texte_chiffre TEXT NOT NULL CHECK (char_length(texte_chiffre) > 0),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT cab_soc_note_etab_id_uq UNIQUE (etablissement_id, id)
);
CREATE INDEX IF NOT EXISTS cab_soc_note_eleve_idx ON public.cab_soc_note (etablissement_id, eleve_ref, cree_le);

CREATE TABLE IF NOT EXISTS public.cab_soc_piece (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    eleve_ref UUID NOT NULL,
    auteur_ref UUID NOT NULL,
    objet_ref UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT cab_soc_piece_etab_id_uq UNIQUE (etablissement_id, id)
);

CREATE TABLE IF NOT EXISTS public.cab_soc_acces (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    acteur_ref UUID NOT NULL,
    categorie TEXT NOT NULL CHECK (char_length(categorie) BETWEEN 1 AND 60),
    objet_ref UUID,
    le TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX IF NOT EXISTS cab_soc_acces_idx ON public.cab_soc_acces (etablissement_id, le);

SELECT cab_poser(ARRAY['cab_psy_note', 'cab_psy_bilan', 'cab_psy_piece', 'cab_psy_acces',
                       'cab_soc_note', 'cab_soc_piece', 'cab_soc_acces']);
