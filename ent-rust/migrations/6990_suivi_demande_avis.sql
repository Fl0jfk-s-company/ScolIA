-- Socle 36 (suivi) : avis au destinataire d'une nouvelle demande « parler à quelqu'un ». Réglage par établissement,
-- activé par défaut (aucune ligne = activé). L'avis est neutre : ni nom d'élève, ni type, ni contenu.
-- Additive et rejouable.

CREATE TABLE IF NOT EXISTS public.ent_sui_demande_reglage (
    etablissement_id UUID PRIMARY KEY CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    avis_destinataire BOOLEAN NOT NULL DEFAULT true,
    modifie_par UUID NOT NULL,
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now()
);

SELECT public.ent_rls_poser(ARRAY['ent_sui_demande_reglage']);
