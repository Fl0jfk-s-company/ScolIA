-- 7497 — Socle 44, pertes et dégradations : réglage « une autre personne doit décider » de la contestation (coché par
-- défaut) et, s'il est décoché, trace au journal du matériel. Additive et rejouable.

ALTER TABLE public.ent_materiel_pertes_reglage
    ADD COLUMN IF NOT EXISTS autre_personne_decide BOOLEAN NOT NULL DEFAULT true;

ALTER TABLE public.ent_materiel_journal DROP CONSTRAINT IF EXISTS ent_materiel_journal_action_check;
ALTER TABLE public.ent_materiel_journal ADD CONSTRAINT ent_materiel_journal_action_check
    CHECK (action IN ('cree', 'prete', 'rendu', 'etat_change', 'importe', 'pointe',
        'proprietaire', 'sortie_proposee', 'proposition_retiree', 'efface', 'sorti', 'contestation_meme_personne'));
