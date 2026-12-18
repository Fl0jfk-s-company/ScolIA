-- Socle 11, lot MB4c (plage 2220–2239) : la session porte l'appareil qui la lie.
-- Réf. : docs/socles/11_MOBILE.md §9.4, R-MO3, R-MO5, R-MO48. Additive et rejouable. La table `ent_mob_appareil` est celle
-- du lot MB4b (migration 2221) ; ce lot n'y touche pas.

-- Appareil qui lie la session (preuve de possession de la clé à chaque écriture) et instant de sa dernière requête
-- signée (un jeton copié sans la clé ne lit que dans les 15 minutes qui suivent celle-ci : R-MO5).
ALTER TABLE ent_session ADD COLUMN IF NOT EXISTS appareil_id UUID NULL;
ALTER TABLE ent_session ADD COLUMN IF NOT EXISTS derniere_signature_le TIMESTAMPTZ NULL;
-- Instant signé (secondes Unix) de la dernière requête qui a ouvert la fenêtre : une signature rejouée n'en ouvre pas
-- une autre.
ALTER TABLE ent_session ADD COLUMN IF NOT EXISTS derniere_signature_t BIGINT NULL;

DO $$
BEGIN
    IF NOT EXISTS (SELECT 1 FROM pg_catalog.pg_constraint
                    WHERE conname = 'ent_session_appareil_id_fkey'
                      AND conrelid = 'public.ent_session'::regclass) THEN
        ALTER TABLE public.ent_session ADD CONSTRAINT ent_session_appareil_id_fkey
            FOREIGN KEY (appareil_id) REFERENCES public.ent_mob_appareil (id) ON DELETE SET NULL;
    END IF;
END $$;

CREATE INDEX IF NOT EXISTS ent_session_appareil_idx ON ent_session (appareil_id) WHERE appareil_id IS NOT NULL;
