-- Socle 18, FO4 : les réponses anonymes encore en file à l'arrêt du service ne sont plus perdues. Une seule ligne par
-- sondage, chiffrée, mélangée, sans compte ni heure, écrite **uniquement à l'arrêt** (jamais à la réponse : la ligne ne
-- suit aucune participation) et effacée dès sa reprise.
CREATE TABLE IF NOT EXISTS public.ent_frm_file_anonyme (
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    formulaire_id UUID NOT NULL,
    contenu TEXT NOT NULL,
    PRIMARY KEY (etablissement_id, formulaire_id),
    CONSTRAINT ent_frm_file_anonyme_form_fk FOREIGN KEY (etablissement_id, formulaire_id)
        REFERENCES public.ent_frm_formulaire (etablissement_id, id) ON DELETE CASCADE
);
SELECT public.ent_rls_poser(ARRAY['ent_frm_file_anonyme']);
