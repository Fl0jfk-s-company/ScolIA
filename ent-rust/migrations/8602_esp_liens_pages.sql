-- Socle 32, lot ET4 — migration 8602 : liens et pages dans un espace (`32_BUREAUTIQUE.md` §10).
-- Un élément `lien` porte une adresse web, un élément `page` un texte simple (jamais de HTML) ; un fichier, ni l'un ni
-- l'autre. L'effacement définitif vide les deux. Additif, rejouable.

ALTER TABLE ent_espace_element ADD COLUMN IF NOT EXISTS url TEXT;
ALTER TABLE ent_espace_element ADD COLUMN IF NOT EXISTS texte TEXT;

ALTER TABLE ent_espace_element DROP CONSTRAINT IF EXISTS ent_espace_element_url_chk;
ALTER TABLE ent_espace_element ADD CONSTRAINT ent_espace_element_url_chk
    CHECK (url IS NULL OR (nature = 'lien' AND length(url) BETWEEN 8 AND 2000 AND url ~ '^https?://[^[:space:]]+$'));
ALTER TABLE ent_espace_element DROP CONSTRAINT IF EXISTS ent_espace_element_texte_chk;
ALTER TABLE ent_espace_element ADD CONSTRAINT ent_espace_element_texte_chk
    CHECK (texte IS NULL OR (nature = 'page' AND length(texte) BETWEEN 1 AND 20000));
ALTER TABLE ent_espace_element DROP CONSTRAINT IF EXISTS ent_espace_element_contenu_chk;
ALTER TABLE ent_espace_element ADD CONSTRAINT ent_espace_element_contenu_chk
    CHECK (etat = 'efface' OR ((nature <> 'lien' OR url IS NOT NULL) AND (nature <> 'page' OR texte IS NOT NULL)));
