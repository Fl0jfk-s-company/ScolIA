-- Socle 1, lot B5 : le rôle d'un accès est l'un des rôles de base connus (docs/SOCLE1_SECURITE.md, B5).
-- `NOT VALID` : les écritures nouvelles sont contrôlées ; aucune ligne existante n'est relue ni ne bloque la mise à jour.
-- Les fonctions fines (surveillant, AED…) sont des rôles paramétrables posés au-dessus du profil « personnel » (D-017).
ALTER TABLE public.ent_membership DROP CONSTRAINT IF EXISTS ent_membership_role_chk;
ALTER TABLE public.ent_membership ADD CONSTRAINT ent_membership_role_chk CHECK (role IN (
    'admin', 'direction', 'administratif', 'cpe', 'compta', 'prof', 'infirmerie', 'psy', 'accueil', 'personnel',
    'parent', 'eleve')) NOT VALID;
