-- Socle 18, FO1 (R-FC72) : l'établissement peut interdire tout usage d'un accord dont le texte n'a pas été relu.
-- Sans ligne : comportement inchangé (le texte non relu reste signalé « provisoire »).
CREATE TABLE IF NOT EXISTS public.ent_acc_reglage (
    etablissement_id UUID PRIMARY KEY,
    exiger_relecture BOOLEAN NOT NULL DEFAULT FALSE,
    maj_par UUID NOT NULL,
    maj_le TIMESTAMPTZ NOT NULL DEFAULT now()
);
SELECT public.ent_rls_poser(ARRAY['ent_acc_reglage']);
