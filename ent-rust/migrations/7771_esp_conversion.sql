-- Socle 32, lot ET5 (`32_BUREAUTIQUE.md` §12) : réglage de la conversion et des aperçus bureautiques. **Éteint** tant que
-- l'établissement ne l'a pas activé ; le seul autre mode est « simulé » : le moteur n'existe pas encore et aucun document
-- n'est envoyé à un service extérieur. Additif, rejouable.

CREATE TABLE IF NOT EXISTS public.ent_bureautique_reglage (
    etablissement_id UUID PRIMARY KEY CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    conversion TEXT NOT NULL DEFAULT 'eteinte' CHECK (conversion IN ('eteinte', 'simulee')),
    regle_par UUID NOT NULL,
    regle_le TIMESTAMPTZ NOT NULL DEFAULT now()
);

SELECT public.ent_rls_poser(ARRAY['ent_bureautique_reglage']);
