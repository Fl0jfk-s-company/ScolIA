-- Socle 24, lot F8 : plafond du cumul des réductions d'une ligne (10000 : aucun plafond). Additive et rejouable.
ALTER TABLE ent_fin_seuil_emission
    ADD COLUMN IF NOT EXISTS plafond_reductions_bps INTEGER NOT NULL DEFAULT 10000
        CHECK (plafond_reductions_bps BETWEEN 0 AND 10000);
