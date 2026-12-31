-- Socle 11, lot MB7 (plage 2220–2239) : baux hors ligne (11_MOBILE.md §12.1, §12.3).
-- Un bail dit ce qu'un téléphone garde, pour qui et jusqu'à quand. Aucune donnée métier : profil, objet, nombre de
-- personnes, sensibilité. Additive et rejouable ; RLS posée ; aucune colonne JSON.

CREATE TABLE IF NOT EXISTS public.ent_mob_bail (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    user_id UUID NOT NULL REFERENCES ent_user (id) ON DELETE CASCADE,
    -- Sans clé étrangère : une session est purgée bien avant la trace du bail.
    session_id UUID NOT NULL,
    appareil_id UUID REFERENCES public.ent_mob_appareil (id) ON DELETE CASCADE,
    profil_code TEXT NOT NULL CHECK (char_length(profil_code) BETWEEN 1 AND 40),
    -- « type:uuid » de l'objet (séance, sortie…), vide si le profil n'en a pas.
    objet_cle TEXT NOT NULL DEFAULT '' CHECK (char_length(objet_cle) <= 80),
    sensibilite TEXT NOT NULL CHECK (sensibilite IN ('C0', 'C1', 'C2', 'C3')),
    nb_personnes INTEGER NOT NULL CHECK (nb_personnes BETWEEN 0 AND 5000),
    emis_le TIMESTAMPTZ NOT NULL,
    expire_le TIMESTAMPTZ NOT NULL,
    etat TEXT NOT NULL CHECK (etat IN ('actif', 'rendu', 'expire', 'purge_demandee', 'purge_confirmee')),
    etat_le TIMESTAMPTZ NOT NULL,
    CONSTRAINT ent_mob_bail_duree_ck CHECK (expire_le > emis_le)
);
CREATE UNIQUE INDEX IF NOT EXISTS ent_mob_bail_actif_uq
    ON public.ent_mob_bail (etablissement_id, session_id, profil_code, objet_cle) WHERE etat = 'actif';
CREATE INDEX IF NOT EXISTS ent_mob_bail_appareil_idx ON public.ent_mob_bail (etablissement_id, appareil_id);
CREATE INDEX IF NOT EXISTS ent_mob_bail_personne_idx ON public.ent_mob_bail (etablissement_id, user_id, emis_le DESC);

SELECT ent_rls_poser(ARRAY['ent_mob_bail']);
