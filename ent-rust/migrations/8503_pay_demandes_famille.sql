-- Socle 25, PAY-216 et PAY-217 (R-P26, S-181) : la famille demande un report d'échéance ou prévient d'une difficulté
-- avant le prélèvement. L'échéance (pièce comptable figée) n'est jamais réécrite : la date acceptée vit ici.
CREATE TABLE IF NOT EXISTS public.ent_pay_demande (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL,
    foyer_id UUID NOT NULL,
    facture_id UUID NOT NULL REFERENCES public.ent_fac_facture (id),
    echeance_id UUID NOT NULL REFERENCES public.ent_fac_echeance (id),
    nature TEXT NOT NULL CHECK (nature IN ('report', 'prevenance')),
    date_souhaitee DATE,
    -- Date fixée par la comptabilité en acceptant : elle l'emporte sur la date souhaitée.
    date_retenue DATE,
    message TEXT NOT NULL DEFAULT '' CHECK (length(message) <= 500),
    statut TEXT NOT NULL DEFAULT 'en_attente' CHECK (statut IN ('en_attente', 'acceptee', 'refusee', 'levee')),
    cree_par UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    traite_par UUID,
    traite_le TIMESTAMPTZ,
    reponse TEXT CHECK (length(reponse) <= 500),
    CHECK ((nature = 'report') = (date_souhaitee IS NOT NULL))
);
-- Une seule demande vivante par échéance.
CREATE UNIQUE INDEX IF NOT EXISTS ent_pay_demande_vivante_idx
    ON public.ent_pay_demande (etablissement_id, echeance_id) WHERE statut NOT IN ('refusee', 'levee');
CREATE INDEX IF NOT EXISTS ent_pay_demande_foyer_idx ON public.ent_pay_demande (etablissement_id, foyer_id, cree_le);

CREATE TABLE IF NOT EXISTS public.ent_pay_demande_reglage (
    etablissement_id UUID PRIMARY KEY,
    reports_par_an SMALLINT NOT NULL DEFAULT 1 CHECK (reports_par_an BETWEEN 0 AND 12),
    report_jours_max SMALLINT NOT NULL DEFAULT 60 CHECK (report_jours_max BETWEEN 1 AND 180)
);
SELECT public.ent_rls_poser(ARRAY['ent_pay_demande', 'ent_pay_demande_reglage']);

-- Écart de lot : la famille a prévenu ou demandé un report.
ALTER TABLE public.ent_pay_lot_ecarte DROP CONSTRAINT IF EXISTS ent_pay_lot_ecarte_code_check;
ALTER TABLE public.ent_pay_lot_ecarte ADD CONSTRAINT ent_pay_lot_ecarte_code_check
    CHECK (code IN ('paiement_manuel', 'mandat_absent', 'mandat_suspendu', 'mandat_caduc', 'mandat_autre_creancier',
        'plan_apurement', 'dossier_suspendu', 'sans_prenotification', 'prenotification_inadaptee', 'deja_presentee',
        'date_trop_proche', 'prelevement_historique', 'reporte_comptabilite', 'retire_a_la_main', 'demande_famille'));
