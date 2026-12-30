-- Socle 11, lot MB4 (plage 2220–2239) : seconde clé d'appareil, sans présence du titulaire, pour signer chaque requête
-- courante. La clé de `cle_publique` demande une authentification à chaque usage : elle reste réservée aux gestes ★.
ALTER TABLE ent_mob_appareil
    ADD COLUMN IF NOT EXISTS cle_courante TEXT CHECK (cle_courante ~ '^[A-Za-z0-9_-]{87}$');
