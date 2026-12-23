-- 2344 — Socle 17 (annonces), lot AN3 : suivi de lecture, prise de connaissance, relance des non-lecteurs (§11).
--
-- Rien de nouveau n'est mesuré : la lecture reste un jour (jamais une heure), la prise de connaissance est le seul
-- geste horodaté et porte l'empreinte de la version prise (S0 du socle 7), ni durée, ni appareil, ni nombre
-- d'ouvertures. Le suivi se calcule à la demande sur les lignes existantes ; seules deux choses s'ajoutent :
-- le compteur de relances de la publication (deux au plus, S17-06) et l'empreinte de la prise de connaissance.
-- Aucune table nouvelle (compteur du test RLS inchangé). Aucun JSON (D-036).
-- Règle 38 : en fin de tableau MIGRATIONS ; les fonctions portent leur `search_path`.

ALTER TABLE public.ent_pub_publication
    ADD COLUMN IF NOT EXISTS nb_relances        SMALLINT NOT NULL DEFAULT 0,
    ADD COLUMN IF NOT EXISTS derniere_relance_le TIMESTAMPTZ;

ALTER TABLE public.ent_pub_publication DROP CONSTRAINT IF EXISTS ent_pub_publication_suivi_chk;
ALTER TABLE public.ent_pub_publication ADD CONSTRAINT ent_pub_publication_suivi_chk CHECK (
    nb_relances BETWEEN 0 AND 2
    AND (nb_relances = 0) = (derniere_relance_le IS NULL)
    -- l'échéance de prise de connaissance n'a de sens que si elle est demandée
    AND (prise_connaissance_requise OR prise_connaissance_echeance IS NULL)
);

-- Une prise de connaissance porte la version prise et son empreinte (preuve) ; elle reste valable tant qu'aucune
-- correction de FOND ne l'a suivie (une correction de forme ne la défait pas) : la personne la refait alors.
ALTER TABLE public.ent_pub_lecture
    ADD COLUMN IF NOT EXISTS pris_connaissance_empreinte TEXT,
    ADD COLUMN IF NOT EXISTS pris_connaissance_version  INTEGER;

ALTER TABLE public.ent_pub_lecture DROP CONSTRAINT IF EXISTS ent_pub_lecture_prise_chk;
ALTER TABLE public.ent_pub_lecture ADD CONSTRAINT ent_pub_lecture_prise_chk CHECK (
    (pris_connaissance_le IS NULL) = (pris_connaissance_empreinte IS NULL)
    AND (pris_connaissance_le IS NULL) = (pris_connaissance_version IS NULL)
    AND (pris_connaissance_empreinte IS NULL OR pris_connaissance_empreinte ~ '^[0-9a-f]{64}$')
);

ALTER TABLE public.ent_pub_journal DROP CONSTRAINT IF EXISTS ent_pub_journal_acte_chk;
ALTER TABLE public.ent_pub_journal ADD CONSTRAINT ent_pub_journal_acte_chk CHECK (acte IN
    ('creee', 'modifiee', 'apercu', 'publiee', 'retiree', 'lue',
     'soumise', 'validee', 'renvoyee', 'programmee', 'programmation_annulee', 'reconfirmation_requise',
     'expiree', 'epinglee', 'desepinglee', 'affichage_regle', 'corrigee',
     'suivi_regle', 'relancee'));

-- « Informations dues » non lues du mois (familles non touchées de façon répétée, ANN-231).
CREATE INDEX IF NOT EXISTS ent_pub_publication_due_idx
    ON public.ent_pub_publication (etablissement_id, publiee_le DESC)
    WHERE statut = 'publiee' AND information_due;
