-- Socle 28, lot MS6 (S-564) : les délais des deux relances d'activation se règlent par établissement (3 et 10 jours par défaut).
ALTER TABLE mes_reglage
    ADD COLUMN IF NOT EXISTS relance_premiere_jours SMALLINT NOT NULL DEFAULT 3,
    ADD COLUMN IF NOT EXISTS relance_seconde_jours SMALLINT NOT NULL DEFAULT 10;
ALTER TABLE mes_reglage DROP CONSTRAINT IF EXISTS mes_reglage_relances_delais_chk;
ALTER TABLE mes_reglage ADD CONSTRAINT mes_reglage_relances_delais_chk CHECK (
    relance_premiere_jours BETWEEN 1 AND 30
    AND relance_seconde_jours > relance_premiere_jours
    AND relance_seconde_jours <= 60);
