-- 7299 — Socle 43 (PS0) : le retrait d'un responsable de groupe ou d'atelier ne SUPPRIME plus sa ligne, même quand la
-- période commençait le jour même. Une période annulée avant d'avoir servi se termine la veille de son début
-- (`au = du - 1`, période vide) : elle n'ouvre aucun droit (les lecteurs filtrent `du <= jour <= au`) et reste dans
-- l'historique. La contrainte de dates et l'exclusion admettent cette période vide. Additive (assouplissement),
-- rejouable : on ne réécrit une contrainte que si elle a encore son ancienne définition.

DO $$
BEGIN
    IF NOT EXISTS (SELECT 1 FROM pg_constraint
                    WHERE conname = 'ent_groupe_resp_dates_chk'
                      AND conrelid = 'public.ent_groupe_responsable'::regclass
                      AND pg_get_constraintdef(oid) LIKE '%du - 1%') THEN
        ALTER TABLE public.ent_groupe_responsable DROP CONSTRAINT IF EXISTS ent_groupe_resp_dates_chk;
        ALTER TABLE public.ent_groupe_responsable ADD CONSTRAINT ent_groupe_resp_dates_chk
            CHECK (au IS NULL OR au >= du - 1);
    END IF;
    -- `daterange(du, du - 1, '[]')` est une erreur : la borne haute est écrite exclusive (`au + 1`, `[)`).
    IF NOT EXISTS (SELECT 1 FROM pg_constraint
                    WHERE conname = 'ent_groupe_resp_sans_chevauchement'
                      AND conrelid = 'public.ent_groupe_responsable'::regclass
                      AND pg_get_constraintdef(oid) LIKE '%au + 1%') THEN
        ALTER TABLE public.ent_groupe_responsable DROP CONSTRAINT IF EXISTS ent_groupe_resp_sans_chevauchement;
        ALTER TABLE public.ent_groupe_responsable ADD CONSTRAINT ent_groupe_resp_sans_chevauchement
            EXCLUDE USING gist (groupe_id WITH =, agent_id WITH =, daterange(du, au + 1, '[)') WITH &&)
            WHERE (agent_id IS NOT NULL);
    END IF;
END
$$;
