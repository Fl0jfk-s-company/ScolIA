-- Fiche 43, R-PS34 (PSC-243, PSC-244) : capacité de sécurité d'une activité, renforts d'une séance et dérogation
-- motivée. Rejouable et additive.
ALTER TABLE ent_per_activite ADD COLUMN IF NOT EXISTS eleves_par_encadrant SMALLINT
    CHECK (eleves_par_encadrant IS NULL OR eleves_par_encadrant BETWEEN 1 AND 200);
-- Accueil collectif de mineurs : le taux de CASF R227-16 s'applique (avec ou sans projet éducatif territorial).
ALTER TABLE ent_per_activite ADD COLUMN IF NOT EXISTS accueil_mineurs TEXT
    CHECK (accueil_mineurs IS NULL OR accueil_mineurs IN ('acm', 'acm_pedt'));
ALTER TABLE ent_per_seance ADD COLUMN IF NOT EXISTS renfort_agent_ids UUID[] NOT NULL DEFAULT '{}';
ALTER TABLE ent_per_seance ADD COLUMN IF NOT EXISTS derogation_effectif INTEGER;
ALTER TABLE ent_per_seance ADD COLUMN IF NOT EXISTS derogation_motif TEXT;
ALTER TABLE ent_per_seance ADD COLUMN IF NOT EXISTS derogation_par_user_id UUID;
