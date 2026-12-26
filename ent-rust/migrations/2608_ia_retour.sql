-- 2608 — Socle 30 (assistant IA), lot CH10 : retours des utilisateurs sur les réponses de l'assistant.
--
-- Un retour = « utile » ou « pas utile » et un motif **d'une liste fermée**. **Aucun texte libre** et jamais le contenu d'une réponse : un retour
-- n'est donc jamais transmis à un fournisseur (R-CH22) et ne peut pas contenir de donnée d'élève. Un retour par personne et par demande
-- (ligne du journal 2601). Aucune colonne JSON, aucun tableau, aucun BYTEA. Additive ; fin de tableau (règle 38).

CREATE TABLE IF NOT EXISTS public.ent_ia_retour (
    id                UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    etablissement_id  UUID NOT NULL,
    user_id           UUID NOT NULL,
    journal_id        UUID NOT NULL,
    tache_code        TEXT NOT NULL,
    appreciation      TEXT NOT NULL,
    motif             TEXT,
    cree_le           TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_ia_retour_appreciation_chk CHECK (appreciation IN ('utile', 'pas_utile')),
    CONSTRAINT ent_ia_retour_motif_chk CHECK (motif IS NULL OR motif IN ('inexact', 'incomplet', 'ton', 'inutilisable', 'sensible', 'autre')),
    CONSTRAINT ent_ia_retour_motif_coherent_chk CHECK (appreciation = 'pas_utile' OR motif IS NULL),
    CONSTRAINT ent_ia_retour_fk FOREIGN KEY (etablissement_id, journal_id) REFERENCES public.ent_ia_journal (etablissement_id, id),
    CONSTRAINT ent_ia_retour_unique UNIQUE (etablissement_id, user_id, journal_id)
);
CREATE INDEX IF NOT EXISTS ent_ia_retour_tache_idx ON public.ent_ia_retour (etablissement_id, tache_code, cree_le DESC);

SELECT ent_rls_poser(ARRAY['ent_ia_retour']);
