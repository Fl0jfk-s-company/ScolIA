//! Lecteur XML minimal et **sûr** pour les relevés camt (aucune dépendance).
//!
//! Choix de sûreté : toute déclaration `<!DOCTYPE` ou `<!ENTITY` est **refusée** (pas d'entités externes ni d'expansion :
//! aucune attaque XXE ni « milliard de rires »), seules les cinq entités prédéfinies et les références numériques sont
//! décodées, la profondeur et le nombre de nœuds sont bornés, et un document **tronqué** (balise non fermée, fin de flux
//! en pleine balise) est refusé en entier. Les préfixes d'espace de noms sont ignorés (nom local seul).

use super::ErreurReleve;

const PROFONDEUR_MAX: usize = 48;
const NOEUDS_MAX: usize = 400_000;

#[derive(Debug, Default, Clone)]
pub struct Noeud {
    pub nom: String,
    pub texte: String,
    pub attrs: Vec<(String, String)>,
    pub enfants: Vec<Noeud>,
}

impl Noeud {
    pub fn enfant(&self, nom: &str) -> Option<&Noeud> {
        self.enfants.iter().find(|n| n.nom == nom)
    }

    pub fn enfants_nommes<'a>(&'a self, nom: &'a str) -> impl Iterator<Item = &'a Noeud> + 'a {
        self.enfants.iter().filter(move |n| n.nom == nom)
    }

    /// Descend un chemin de noms locaux (`Acct/Id/IBAN`).
    pub fn chemin(&self, chemin: &str) -> Option<&Noeud> {
        let mut n = self;
        for p in chemin.split('/') {
            n = n.enfant(p)?;
        }
        Some(n)
    }

    pub fn texte_chemin(&self, chemin: &str) -> Option<&str> {
        let t = self.chemin(chemin)?.texte.trim();
        if t.is_empty() {
            None
        } else {
            Some(t)
        }
    }

    pub fn attr(&self, nom: &str) -> Option<&str> {
        self.attrs.iter().find(|(k, _)| k == nom).map(|(_, v)| v.as_str())
    }
}

fn nom_local(s: &str) -> &str {
    s.rsplit_once(':').map(|(_, l)| l).unwrap_or(s)
}

fn decoder(s: &str) -> Result<String, ErreurReleve> {
    if !s.contains('&') {
        return Ok(s.to_string());
    }
    let mut out = String::with_capacity(s.len());
    let mut reste = s;
    while let Some(i) = reste.find('&') {
        out.push_str(&reste[..i]);
        let apres = &reste[i + 1..];
        let Some(j) = apres.find(';') else {
            return Err(ErreurReleve::Xml("entité non terminée"));
        };
        let ent = &apres[..j];
        match ent {
            "amp" => out.push('&'),
            "lt" => out.push('<'),
            "gt" => out.push('>'),
            "quot" => out.push('"'),
            "apos" => out.push('\''),
            _ if ent.starts_with("#x") || ent.starts_with("#X") => {
                let c = u32::from_str_radix(&ent[2..], 16).ok().and_then(char::from_u32);
                out.push(c.ok_or(ErreurReleve::Xml("référence numérique invalide"))?);
            }
            _ if ent.starts_with('#') => {
                let c = ent[1..].parse::<u32>().ok().and_then(char::from_u32);
                out.push(c.ok_or(ErreurReleve::Xml("référence numérique invalide"))?);
            }
            _ => return Err(ErreurReleve::Xml("entité inconnue refusée")),
        }
        reste = &apres[j + 1..];
    }
    out.push_str(reste);
    Ok(out)
}

/// Lit le document et rend sa racine. Refuse le contenu après la racine autre que blancs, commentaires et instructions.
pub fn lire(doc: &str) -> Result<Noeud, ErreurReleve> {
    let doc = doc.strip_prefix('\u{feff}').unwrap_or(doc);
    let o = doc.as_bytes();
    let mut i = 0usize;
    let mut pile: Vec<Noeud> = Vec::new();
    let mut racine: Option<Noeud> = None;
    let mut nb = 0usize;
    while i < o.len() {
        if o[i] != b'<' {
            let fin = doc[i..].find('<').map(|k| i + k).unwrap_or(o.len());
            let t = &doc[i..fin];
            if let Some(courant) = pile.last_mut() {
                courant.texte.push_str(&decoder(t)?);
            } else if !t.trim().is_empty() {
                return Err(ErreurReleve::Xml("texte hors de la racine"));
            }
            i = fin;
            continue;
        }
        let reste = &doc[i..];
        if reste.starts_with("<?") {
            let k = reste.find("?>").ok_or(ErreurReleve::Xml("instruction non terminée"))?;
            i += k + 2;
        } else if reste.starts_with("<!--") {
            let k = reste.find("-->").ok_or(ErreurReleve::Xml("commentaire non terminé"))?;
            i += k + 3;
        } else if reste.starts_with("<![CDATA[") {
            let k = reste.find("]]>").ok_or(ErreurReleve::Xml("CDATA non terminé"))?;
            let contenu = &reste[9..k];
            pile.last_mut().ok_or(ErreurReleve::Xml("CDATA hors de la racine"))?.texte.push_str(contenu);
            i += k + 3;
        } else if reste.starts_with("<!") {
            return Err(ErreurReleve::Xml("DOCTYPE et entités déclarées refusés"));
        } else if reste.starts_with("</") {
            let k = reste.find('>').ok_or(ErreurReleve::Xml("balise fermante non terminée"))?;
            let nom = nom_local(reste[2..k].trim());
            let n = pile.pop().ok_or(ErreurReleve::Xml("balise fermante orpheline"))?;
            if n.nom != nom {
                return Err(ErreurReleve::Xml("balises mal imbriquées"));
            }
            match pile.last_mut() {
                Some(p) => p.enfants.push(n),
                None => {
                    if racine.is_some() {
                        return Err(ErreurReleve::Xml("plusieurs racines"));
                    }
                    racine = Some(n);
                }
            }
            i += k + 1;
        } else {
            // Balise ouvrante : on cherche son `>` en respectant les guillemets des attributs.
            let mut j = i + 1;
            let mut guillemet: Option<u8> = None;
            while j < o.len() {
                match (guillemet, o[j]) {
                    (None, b'"') | (None, b'\'') => guillemet = Some(o[j]),
                    (Some(q), c) if c == q => guillemet = None,
                    (None, b'>') => break,
                    _ => {}
                }
                j += 1;
            }
            if j >= o.len() {
                return Err(ErreurReleve::Xml("document tronqué (balise non terminée)"));
            }
            let mut interieur = &doc[i + 1..j];
            let auto_fermante = interieur.ends_with('/');
            if auto_fermante {
                interieur = &interieur[..interieur.len() - 1];
            }
            let (nom_brut, attrs_brut) = match interieur.find(char::is_whitespace) {
                Some(k) => (&interieur[..k], &interieur[k..]),
                None => (interieur, ""),
            };
            if nom_brut.is_empty() {
                return Err(ErreurReleve::Xml("balise sans nom"));
            }
            nb += 1;
            if nb > NOEUDS_MAX {
                return Err(ErreurReleve::Xml("document trop volumineux"));
            }
            let mut n = Noeud { nom: nom_local(nom_brut).to_string(), ..Default::default() };
            n.attrs = attributs(attrs_brut)?;
            if auto_fermante {
                match pile.last_mut() {
                    Some(p) => p.enfants.push(n),
                    None => {
                        if racine.is_some() {
                            return Err(ErreurReleve::Xml("plusieurs racines"));
                        }
                        racine = Some(n);
                    }
                }
            } else {
                if racine.is_some() && pile.is_empty() {
                    return Err(ErreurReleve::Xml("plusieurs racines"));
                }
                if pile.len() >= PROFONDEUR_MAX {
                    return Err(ErreurReleve::Xml("imbrication trop profonde"));
                }
                pile.push(n);
            }
            i = j + 1;
        }
    }
    if !pile.is_empty() {
        return Err(ErreurReleve::Xml("document tronqué (balise non fermée)"));
    }
    racine.ok_or(ErreurReleve::Xml("document vide"))
}

fn attributs(s: &str) -> Result<Vec<(String, String)>, ErreurReleve> {
    let mut out = Vec::new();
    let mut r = s.trim_start();
    while !r.is_empty() {
        let eq = r.find('=').ok_or(ErreurReleve::Xml("attribut sans valeur"))?;
        let nom = nom_local(r[..eq].trim()).to_string();
        let apres = r[eq + 1..].trim_start();
        let q = apres.chars().next().ok_or(ErreurReleve::Xml("attribut sans valeur"))?;
        if q != '"' && q != '\'' {
            return Err(ErreurReleve::Xml("attribut non guillemeté"));
        }
        let fin = apres[1..].find(q).ok_or(ErreurReleve::Xml("attribut non terminé"))?;
        out.push((nom, decoder(&apres[1..1 + fin])?));
        r = apres[fin + 2..].trim_start();
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lit_un_arbre_simple_et_ignore_les_prefixes() {
        let n = lire("<?xml version=\"1.0\"?><a:Doc xmlns:a=\"x\"><a:Amt Ccy=\"EUR\">80.00</a:Amt><b/></a:Doc>").unwrap();
        assert_eq!(n.nom, "Doc");
        assert_eq!(n.chemin("Amt").unwrap().attr("Ccy"), Some("EUR"));
        assert_eq!(n.texte_chemin("Amt"), Some("80.00"));
        assert!(n.enfant("b").is_some());
    }

    #[test]
    fn refuse_doctype_entites_et_documents_tronques() {
        assert!(lire("<!DOCTYPE x [<!ENTITY a \"b\">]><x>&a;</x>").is_err());
        assert!(lire("<x>&inconnue;</x>").is_err());
        assert!(lire("<x><y>texte</y>").is_err());
        assert!(lire("<x><y>texte</y").is_err());
        assert!(lire("<x></y>").is_err());
        assert!(lire("<x/><y/>").is_err());
        assert!(lire("").is_err());
    }

    #[test]
    fn decode_les_entites_predefinies_et_numeriques() {
        let n = lire("<x>A &amp; B &#233; &#xE9; <![CDATA[<c>]]></x>").unwrap();
        assert_eq!(n.texte, "A & B é é <c>");
    }

    #[test]
    fn borne_la_profondeur() {
        let profond = format!("{}{}", "<a>".repeat(60), "</a>".repeat(60));
        assert!(lire(&profond).is_err());
    }
}
