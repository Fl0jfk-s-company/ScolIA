-- 6811 — Lot de prélèvements préparé seul au jour choisi (EQ048). Coupé par défaut ; rien ne part sans validation.
-- Additive et rejouable.

ALTER TABLE ent_fin_parametres
    ADD COLUMN IF NOT EXISTS lot_prelevement_jour SMALLINT,
    ADD COLUMN IF NOT EXISTS lot_prelevement_annonce_le DATE;
ALTER TABLE ent_fin_parametres DROP CONSTRAINT IF EXISTS ent_fin_parametres_lot_jour_chk;
ALTER TABLE ent_fin_parametres ADD CONSTRAINT ent_fin_parametres_lot_jour_chk
    CHECK (lot_prelevement_jour IS NULL OR lot_prelevement_jour BETWEEN 1 AND 28);

-- Famille retirée du lot ou reportée : le choix tient jusqu'à la date dite, même si le lot est recalculé.
CREATE TABLE IF NOT EXISTS public.ent_fin_lot_report (
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    foyer_id UUID NOT NULL,
    jusqu_au DATE NOT NULL,
    motif TEXT NOT NULL CHECK (length(btrim(motif)) BETWEEN 3 AND 300),
    cree_par UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (etablissement_id, foyer_id),
    CONSTRAINT ent_fin_lot_report_foyer_fk FOREIGN KEY (etablissement_id, foyer_id)
        REFERENCES public.ent_foyer (etablissement_id, id) ON DELETE CASCADE
);
SELECT public.ent_rls_poser(ARRAY['ent_fin_lot_report']);

-- Les lots du socle 25 disent aussi pourquoi une famille reportée n'y est pas.
ALTER TABLE public.ent_pay_lot_ecarte DROP CONSTRAINT IF EXISTS ent_pay_lot_ecarte_code_check;
ALTER TABLE public.ent_pay_lot_ecarte ADD CONSTRAINT ent_pay_lot_ecarte_code_check CHECK (code IN ('paiement_manuel',
    'mandat_absent', 'mandat_suspendu', 'mandat_caduc', 'mandat_autre_creancier', 'plan_apurement', 'dossier_suspendu',
    'sans_prenotification', 'prenotification_inadaptee', 'deja_presentee', 'date_trop_proche', 'prelevement_historique',
    'reporte_comptabilite'));
