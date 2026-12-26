-- Délai d'échéance d'une facture de famille sans échéancier, en jours après l'émission (comptabilité : prévisionnel de trésorerie).
-- Additive et rejouable. Réglable par établissement ; 30 jours par défaut.
ALTER TABLE ent_fin_parametres
    ADD COLUMN IF NOT EXISTS delai_echeance_famille_jours SMALLINT NOT NULL DEFAULT 30
    CHECK (delai_echeance_famille_jours BETWEEN 0 AND 365);
