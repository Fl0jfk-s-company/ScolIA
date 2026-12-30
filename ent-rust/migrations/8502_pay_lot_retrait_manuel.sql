-- Socle 25 (PAY-132) : une famille peut être retirée à la main d'un lot de prélèvements (le lot se refait sans elle).
ALTER TABLE public.ent_pay_lot_ecarte DROP CONSTRAINT IF EXISTS ent_pay_lot_ecarte_code_check;
ALTER TABLE public.ent_pay_lot_ecarte ADD CONSTRAINT ent_pay_lot_ecarte_code_check
    CHECK (code IN ('paiement_manuel', 'mandat_absent', 'mandat_suspendu', 'mandat_caduc', 'mandat_autre_creancier',
        'plan_apurement', 'dossier_suspendu', 'sans_prenotification', 'prenotification_inadaptee', 'deja_presentee',
        'date_trop_proche', 'prelevement_historique', 'reporte_comptabilite', 'retire_a_la_main'));
