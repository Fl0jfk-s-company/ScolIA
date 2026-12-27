-- Socle 18, lot FO3 — migration 7213 : une demande de signature se conclut une seule fois.
--
-- `conclue_le` est posée dès que la réponse signée a été traitée, quel que soit le résultat (accord, refus ou réponse
-- inchangée). Sans elle, une signature non consommée pouvait redonner un accord retiré depuis. Additif, rejouable.

ALTER TABLE ent_acc_signature_demande ADD COLUMN IF NOT EXISTS conclue_le TIMESTAMPTZ;
