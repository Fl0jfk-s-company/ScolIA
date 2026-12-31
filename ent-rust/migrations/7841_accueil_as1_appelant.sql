-- Socle 14, AS1 : la recherche d'un appelant par son numéro est journalisée comme les autres lectures de l'accueil.
-- Numérotée après 7830, qui a déjà élargi la même contrainte à `main_courante`.
ALTER TABLE public.ent_accueil_lecture DROP CONSTRAINT IF EXISTS ent_accueil_lecture_objet_check;
ALTER TABLE public.ent_accueil_lecture ADD CONSTRAINT ent_accueil_lecture_objet_check
    CHECK (objet IN ('presents', 'registre', 'main_courante', 'appelant'));
