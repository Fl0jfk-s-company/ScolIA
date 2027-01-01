-- Socle 44, RM5 : un état des lieux peut désigner une chambre d'internat, pour suivre les entrées et les sorties
-- manquantes de l'année. Additive et rejouable (E8).
ALTER TABLE public.ent_materiel_etat_lieux ADD COLUMN IF NOT EXISTS chambre_id UUID;
CREATE INDEX IF NOT EXISTS ent_materiel_etat_lieux_chambre_idx
    ON public.ent_materiel_etat_lieux (etablissement_id, chambre_id, fait_le) WHERE chambre_id IS NOT NULL;
