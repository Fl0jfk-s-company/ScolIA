-- Socle 25, contre-revue de sécurité de la PR 643 (2026-12-24), points 1 et 2 : le mandat d'un remboursement par virement est
-- figé à la première validation (version et empreinte de l'IBAN), puis revérifié à la seconde validation et à la remise : un IBAN
-- changé entre-temps (renouvellement du mandat) bloque le virement au lieu de partir sur un compte que personne n'a validé.
-- Colonnes facultatives : les remboursements existants et les chèques ne changent pas. Le déclencheur
-- ent_pay_remboursement_garde laisse évoluer ces colonnes (il ne fige que le montant, le foyer, le mode, le mandat et le demandeur).
ALTER TABLE public.ent_pay_remboursement
    ADD COLUMN IF NOT EXISTS mandat_version INT,
    ADD COLUMN IF NOT EXISTS mandat_empreinte TEXT;
