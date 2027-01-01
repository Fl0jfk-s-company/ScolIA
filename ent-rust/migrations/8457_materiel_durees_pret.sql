-- 8457 — RM2 : durée de prêt habituelle par catégorie, qui préremplit la date de retour (modifiable). Additive et rejouable.
CREATE TABLE IF NOT EXISTS public.ent_materiel_duree_pret (
    etablissement_id  UUID NOT NULL,
    categorie         TEXT NOT NULL,
    jours             INTEGER NOT NULL,
    CONSTRAINT ent_materiel_duree_pret_pkey PRIMARY KEY (etablissement_id, categorie),
    CONSTRAINT ent_materiel_duree_pret_categorie_chk CHECK (char_length(categorie) BETWEEN 1 AND 40),
    CONSTRAINT ent_materiel_duree_pret_jours_chk CHECK (jours BETWEEN 1 AND 730)
);
SELECT ent_rls_poser(ARRAY['ent_materiel_duree_pret']);
