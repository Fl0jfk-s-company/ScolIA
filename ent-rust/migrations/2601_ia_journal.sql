-- 2601 — Socle 30 (assistant IA), lot CH2 : journal de l'IA (ajout seul, sans contenu) et marque d'origine du journal métier.
--
-- Conception : docs/socles/30_ASSISTANT_IA.md §26, LOTS_IA_FICHES_CODE CH2. Une ligne par demande à l'assistant : qui, quelle tâche, avec ou sans
-- modèle, quelle décision, quelle mesure. **Jamais** le texte d'une question ni d'une réponse (R-CH14). Les lignes filles disent quelles capacités
-- ont été appelées et quelle classe de données a été vue. Ajout seul (même philosophie que 091), RLS standard.
-- Aucune colonne JSON, aucun tableau, aucun BYTEA. Additive ; fin de tableau (règle 38).

CREATE TABLE IF NOT EXISTS public.ent_ia_journal (
    id                 UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    etablissement_id   UUID NOT NULL,
    acteur_user_id     UUID NOT NULL,
    profil             TEXT NOT NULL,
    tache_code         TEXT NOT NULL,
    mode               TEXT NOT NULL,
    decision           TEXT NOT NULL,
    fournisseur_code   TEXT,
    jetons_entree      INTEGER,
    jetons_sortie      INTEGER,
    duree_ms           INTEGER,
    created_at         TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_ia_journal_profil_chk CHECK (profil IN ('personnel', 'responsable', 'eleve_majeur', 'eleve_mineur')),
    CONSTRAINT ent_ia_journal_mode_chk CHECK (mode IN ('avec_modele', 'sans_modele')),
    CONSTRAINT ent_ia_journal_decision_chk CHECK (decision IN ('repondu', 'indisponible', 'refuse', 'partiel')),
    CONSTRAINT ent_ia_journal_tache_chk CHECK (char_length(tache_code) BETWEEN 1 AND 80),
    CONSTRAINT ent_ia_journal_mesure_chk CHECK ((jetons_entree IS NULL OR jetons_entree >= 0)
        AND (jetons_sortie IS NULL OR jetons_sortie >= 0) AND (duree_ms IS NULL OR duree_ms >= 0)),
    CONSTRAINT ent_ia_journal_etab_id_uniq UNIQUE (etablissement_id, id)
);
CREATE INDEX IF NOT EXISTS ent_ia_journal_jour_idx ON public.ent_ia_journal (etablissement_id, created_at DESC);
CREATE INDEX IF NOT EXISTS ent_ia_journal_acteur_idx ON public.ent_ia_journal (etablissement_id, acteur_user_id, created_at DESC);

CREATE TABLE IF NOT EXISTS public.ent_ia_journal_capacite (
    id                 UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    etablissement_id   UUID NOT NULL,
    journal_id         UUID NOT NULL,
    capacite_id        TEXT NOT NULL,
    nb_lignes          INTEGER NOT NULL DEFAULT 0,
    refusee            BOOLEAN NOT NULL DEFAULT false,
    created_at         TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_ia_journal_capacite_nb_chk CHECK (nb_lignes >= 0),
    CONSTRAINT ent_ia_journal_capacite_id_chk CHECK (char_length(capacite_id) BETWEEN 1 AND 120),
    CONSTRAINT ent_ia_journal_capacite_fk FOREIGN KEY (etablissement_id, journal_id) REFERENCES public.ent_ia_journal (etablissement_id, id),
    CONSTRAINT ent_ia_journal_capacite_etab_id_uniq UNIQUE (etablissement_id, id)
);
CREATE INDEX IF NOT EXISTS ent_ia_journal_capacite_journal_idx ON public.ent_ia_journal_capacite (etablissement_id, journal_id);

-- Classes de données vues par la demande. C3 et C4 sont **refusées par la base** : elles ne sont jamais journalisées comme servies en classe standard.
CREATE TABLE IF NOT EXISTS public.ent_ia_journal_donnee (
    id                 UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    etablissement_id   UUID NOT NULL,
    journal_id         UUID NOT NULL,
    classe_sensibilite TEXT NOT NULL,
    nb_elements        INTEGER NOT NULL DEFAULT 0,
    created_at         TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_ia_journal_donnee_classe_chk CHECK (classe_sensibilite IN ('C0', 'C1', 'C2')),
    CONSTRAINT ent_ia_journal_donnee_nb_chk CHECK (nb_elements >= 0),
    CONSTRAINT ent_ia_journal_donnee_fk FOREIGN KEY (etablissement_id, journal_id) REFERENCES public.ent_ia_journal (etablissement_id, id),
    CONSTRAINT ent_ia_journal_donnee_etab_id_uniq UNIQUE (etablissement_id, id)
);

-- Ajout seul : ni UPDATE ni DELETE, y compris pour le rôle applicatif (la purge du détail passera par une procédure dédiée, lot suivant).
CREATE OR REPLACE FUNCTION ent_ia_journal_ajout_seul() RETURNS trigger AS $$
BEGIN
    RAISE EXCEPTION '% est en ajout seul (% interdit)', TG_TABLE_NAME, TG_OP USING ERRCODE = '42501';
END;
$$ LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp;

CREATE OR REPLACE TRIGGER ent_ia_journal_ajout_seul_trg BEFORE UPDATE OR DELETE ON public.ent_ia_journal
    FOR EACH ROW EXECUTE FUNCTION ent_ia_journal_ajout_seul();
CREATE OR REPLACE TRIGGER ent_ia_journal_capacite_ajout_seul_trg BEFORE UPDATE OR DELETE ON public.ent_ia_journal_capacite
    FOR EACH ROW EXECUTE FUNCTION ent_ia_journal_ajout_seul();
CREATE OR REPLACE TRIGGER ent_ia_journal_donnee_ajout_seul_trg BEFORE UPDATE OR DELETE ON public.ent_ia_journal_donnee
    FOR EACH ROW EXECUTE FUNCTION ent_ia_journal_ajout_seul();

-- Marque d'origine du journal métier : un fait exécuté depuis un brouillon de l'assistant porte l'acteur réel et son origine (R-CH20).
ALTER TABLE public.ent_journal_modif ADD COLUMN IF NOT EXISTS origine TEXT;
DO $$ BEGIN
    ALTER TABLE public.ent_journal_modif ADD CONSTRAINT ent_journal_modif_origine_chk
        CHECK (origine IS NULL OR origine ~ '^(assistant|palette|regle|controle):[0-9a-f-]{36}$');
EXCEPTION WHEN duplicate_object THEN NULL;
END $$;

SELECT ent_rls_poser(ARRAY['ent_ia_journal', 'ent_ia_journal_capacite', 'ent_ia_journal_donnee']);
