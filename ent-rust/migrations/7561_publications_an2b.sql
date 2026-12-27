-- Socle 17, lot AN2b : le valideur modifie puis renvoie à l'auteur pour accord ; délégation de la validation par
-- rubrique (datée, révocable).
ALTER TABLE public.ent_pub_publication
    ADD COLUMN IF NOT EXISTS co_auteur_user_id UUID REFERENCES public.ent_user (id) ON DELETE RESTRICT,
    ADD COLUMN IF NOT EXISTS accord_version    INTEGER;

CREATE TABLE IF NOT EXISTS public.ent_pub_validation_delegation (
    id               UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL,
    rubrique_id      UUID NOT NULL,
    user_id          UUID NOT NULL REFERENCES public.ent_user (id) ON DELETE RESTRICT,
    delegant_user_id UUID NOT NULL REFERENCES public.ent_user (id) ON DELETE RESTRICT,
    debut            DATE NOT NULL,
    fin              DATE NOT NULL,
    revoquee_le      TIMESTAMPTZ,
    cree_le          TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_pub_vd_dates_chk CHECK (fin >= debut),
    CONSTRAINT ent_pub_vd_soi_chk CHECK (user_id <> delegant_user_id),
    CONSTRAINT ent_pub_vd_rubrique_fk FOREIGN KEY (etablissement_id, rubrique_id)
        REFERENCES public.ent_pub_rubrique (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_pub_vd_user_idx
    ON public.ent_pub_validation_delegation (etablissement_id, user_id, fin);

ALTER TABLE public.ent_pub_journal DROP CONSTRAINT IF EXISTS ent_pub_journal_acte_chk;
ALTER TABLE public.ent_pub_journal ADD CONSTRAINT ent_pub_journal_acte_chk CHECK (acte IN
    ('creee', 'modifiee', 'apercu', 'publiee', 'retiree', 'lue',
     'soumise', 'validee', 'renvoyee', 'programmee', 'programmation_annulee', 'reconfirmation_requise',
     'expiree', 'epinglee', 'desepinglee', 'affichage_regle', 'corrigee',
     'suivi_regle', 'relancee', 'preuve_exportee',
     'modifiee_par_valideur', 'accord_auteur', 'avis_retrait'));

SELECT ent_rls_poser(ARRAY['ent_pub_validation_delegation']);
