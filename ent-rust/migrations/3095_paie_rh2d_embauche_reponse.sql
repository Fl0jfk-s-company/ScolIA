-- 3095 — Socle 49 (paie), lot RH2d : réponse du futur salarié par le lien d'embauche (`docs/socles/49_PAIE.md` §10, D-027 C).
-- Coordonnées et personne à prévenir seulement : ni NIR, ni IBAN, ni pièce. Une réponse par lien. Additive et rejouable.
CREATE TABLE IF NOT EXISTS public.ent_rh_embauche_reponse (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    lien_id UUID NOT NULL,
    salarie_id UUID NOT NULL,
    telephone TEXT CHECK (telephone IS NULL OR char_length(telephone) <= 30),
    courriel TEXT CHECK (courriel IS NULL OR char_length(courriel) <= 160),
    adresse TEXT CHECK (adresse IS NULL OR char_length(adresse) <= 300),
    urgence_nom TEXT CHECK (urgence_nom IS NULL OR char_length(urgence_nom) <= 120),
    urgence_telephone TEXT CHECK (urgence_telephone IS NULL OR char_length(urgence_telephone) <= 30),
    recu_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_rh_embauche_reponse_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_rh_embauche_reponse_lien_uq UNIQUE (etablissement_id, lien_id),
    CONSTRAINT ent_rh_embauche_reponse_lien_fk FOREIGN KEY (etablissement_id, lien_id)
        REFERENCES public.ent_rh_embauche_lien (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_rh_embauche_reponse_salarie_fk FOREIGN KEY (etablissement_id, salarie_id)
        REFERENCES public.ent_rh_salarie (etablissement_id, id) ON DELETE RESTRICT
);

SELECT public.ent_rh_journal_autoriser('embauche_reponse_recue,embauche_reponses_lues');

SELECT ent_rls_poser(ARRAY['ent_rh_embauche_reponse']);
