-- Bascule d'année (EQ028) : un régime demandé dans un dossier validé est programmé au premier jour
-- de la nouvelle année. La période créée garde la trace du dossier, pour la retirer si la famille
-- se désiste, sans jamais toucher à un changement saisi à la main.
ALTER TABLE ent_eleve_periode ADD COLUMN IF NOT EXISTS source_dossier_id UUID;

CREATE INDEX IF NOT EXISTS ent_eleve_periode_dossier_idx
    ON ent_eleve_periode (etablissement_id, source_dossier_id)
    WHERE source_dossier_id IS NOT NULL;
