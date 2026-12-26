-- Socle 7, habillage des documents : le logo de l'établissement et les réglages de départ.
-- Additive et rejouable. Le logo est un objet du magasin (clé opaque), jamais un contenu en base (E5).
ALTER TABLE ent_doc_identite
    ADD COLUMN IF NOT EXISTS logo_cle TEXT CHECK (logo_cle IS NULL OR length(logo_cle) <= 300);

-- Départ : style contemporain, fenêtre d'enveloppe à droite (usage français). Les lignes déjà réglées ne changent pas.
ALTER TABLE ent_doc_identite ALTER COLUMN style_code SET DEFAULT 'contemporaine';
ALTER TABLE ent_doc_identite ALTER COLUMN fenetre_enveloppe SET DEFAULT 'droite';
