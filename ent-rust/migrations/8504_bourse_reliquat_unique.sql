-- Socle 26, B4 : un reliquat de bourse d'un dossier ne se porte qu'une fois en crédit, même à deux clics simultanés.
CREATE UNIQUE INDEX IF NOT EXISTS ent_pay_credit_reliquat_uniq
    ON public.ent_pay_credit (etablissement_id, motif)
    WHERE origine = 'excedent_bourse' AND motif LIKE 'Reliquat de bourse, dossier %';
