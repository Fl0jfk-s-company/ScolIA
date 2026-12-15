-- 2343 — Socle 17 (annonces), lot AN2a : cycle de vie des publications (§9 de la conception).
--
-- Validation à quatre yeux (soumise → validée | renvoyée), programmation (à l'heure dite, aperçu recalculé,
-- reconfirmation si l'audience varie de plus de 5 %), période d'affichage et expiration, épingle (au plus 30 jours),
-- corrections par version (forme | fond, motif). Aucun JSON ; les actes restent en ajout seul dans le journal.
-- Règle 38 : en fin de tableau MIGRATIONS ; les fonctions portent leur `search_path`.

ALTER TABLE public.ent_pub_publication
    ADD COLUMN IF NOT EXISTS soumise_le                  TIMESTAMPTZ,
    ADD COLUMN IF NOT EXISTS soumise_empreinte           TEXT,
    ADD COLUMN IF NOT EXISTS valide_par_user_id          UUID REFERENCES public.ent_user (id) ON DELETE RESTRICT,
    ADD COLUMN IF NOT EXISTS validee_le                  TIMESTAMPTZ,
    ADD COLUMN IF NOT EXISTS validee_version             INTEGER,
    ADD COLUMN IF NOT EXISTS renvoi_commentaire          TEXT,
    ADD COLUMN IF NOT EXISTS programmee_nb_destinataires INTEGER,
    ADD COLUMN IF NOT EXISTS reconfirmation_requise      BOOLEAN NOT NULL DEFAULT false,
    ADD COLUMN IF NOT EXISTS affichage_jusqu_au          DATE,
    ADD COLUMN IF NOT EXISTS expiree_le                  TIMESTAMPTZ;

ALTER TABLE public.ent_pub_publication DROP CONSTRAINT IF EXISTS ent_pub_publication_cycle_chk;
ALTER TABLE public.ent_pub_publication ADD CONSTRAINT ent_pub_publication_cycle_chk CHECK (
    -- une validation porte son valideur, sa date et la version vue
    ((valide_par_user_id IS NULL) = (validee_le IS NULL) AND (validee_le IS NULL) = (validee_version IS NULL))
    -- un renvoi porte un commentaire
    AND (statut <> 'renvoyee' OR COALESCE(char_length(btrim(renvoi_commentaire)) BETWEEN 1 AND 300, false))
    -- une programmation porte son heure et le nombre de destinataires confirmé
    AND (statut <> 'programmee' OR (programmee_le IS NOT NULL AND programmee_nb_destinataires IS NOT NULL))
    AND (reconfirmation_requise = false OR statut = 'programmee')
    AND (statut <> 'expiree' OR expiree_le IS NOT NULL)
    -- la validation se fait à quatre yeux : jamais l'auteur lui-même
    AND (valide_par_user_id IS NULL OR valide_par_user_id <> auteur_user_id)
);

ALTER TABLE public.ent_pub_journal DROP CONSTRAINT IF EXISTS ent_pub_journal_acte_chk;
ALTER TABLE public.ent_pub_journal ADD CONSTRAINT ent_pub_journal_acte_chk CHECK (acte IN
    ('creee', 'modifiee', 'apercu', 'publiee', 'retiree', 'lue',
     'soumise', 'validee', 'renvoyee', 'programmee', 'programmation_annulee', 'reconfirmation_requise',
     'expiree', 'epinglee', 'desepinglee', 'affichage_regle', 'corrigee'));

-- Les corrections sont des versions : le type et le motif vont ensemble (une version initiale n'a ni l'un ni l'autre).
ALTER TABLE public.ent_pub_version DROP CONSTRAINT IF EXISTS ent_pub_version_correction_motif_chk;
ALTER TABLE public.ent_pub_version ADD CONSTRAINT ent_pub_version_correction_motif_chk CHECK (
    (type_correction IS NULL AND motif IS NULL)
    OR (type_correction IS NOT NULL AND COALESCE(char_length(btrim(motif)) BETWEEN 1 AND 300, false))
);

-- Fenêtre de lecture des « publications reçues » et des échéances.
CREATE INDEX IF NOT EXISTS ent_pub_publication_echeance_idx
    ON public.ent_pub_publication (etablissement_id, statut, programmee_le, affichage_jusqu_au)
    WHERE statut IN ('programmee', 'publiee');
