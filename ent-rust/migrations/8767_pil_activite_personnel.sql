-- Socle 47, lot PI9 (R-PI21, R-PI41) : indicateurs collectifs d'activité des personnels, désactivés par défaut. Leur activation
-- suppose l'information des personnels (et la consultation du CSE dans le privé d'au moins 50 personnels), attestée ici.
-- Aucune valeur n'est enregistrée : elles sont calculées à la demande. Additive et rejouable.

CREATE TABLE IF NOT EXISTS public.pil_attestation_personnel (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    indicateur_code TEXT NOT NULL CHECK (indicateur_code IN ('cahier_tenue', 'appels_realises', 'delai_reponse')),
    nature TEXT NOT NULL CHECK (nature IN ('information', 'consultation_cse', 'consultation_instance')),
    date_acte DATE NOT NULL,
    instance_libelle TEXT CHECK (instance_libelle IS NULL OR char_length(btrim(instance_libelle)) BETWEEN 1 AND 200),
    saisi_par_user_id UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX IF NOT EXISTS pil_attestation_personnel_idx ON public.pil_attestation_personnel (etablissement_id, indicateur_code);

CREATE TABLE IF NOT EXISTS public.pil_activite_activation (
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    indicateur_code TEXT NOT NULL CHECK (indicateur_code IN ('cahier_tenue', 'appels_realises', 'delai_reponse')),
    actif BOOLEAN NOT NULL DEFAULT false,
    modifie_par_user_id UUID NOT NULL,
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (etablissement_id, indicateur_code)
);

SELECT ent_rls_poser(ARRAY['pil_attestation_personnel', 'pil_activite_activation']);
