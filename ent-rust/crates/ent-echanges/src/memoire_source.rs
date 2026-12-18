//! Mémoire de la source (§6.6) : empreinte de la dernière valeur **reçue** d'une source, jamais la valeur.
//!
//! Le moteur compare trois valeurs (ce que la source disait, ce que ScolIA contient, ce que la source
//! dit maintenant) sans conserver la valeur de la source : seule son **empreinte** est gardée.
//!
//! **Clé (décision X2a).** Pas de nouvelle infrastructure de clés : l'empreinte est un HMAC-SHA-256
//! calculé par `ent_auth::SecretBox::hmac_hex`, sous une clé **dérivée de `ENT_SECRETS_KEY` pour cet
//! usage et cet établissement** (`purpose = "echanges-source-v{version_cle}:{etablissement}"`).
//! Une base volée sans le secret serveur ne permet donc ni de retrouver une valeur par force brute
//! ni de comparer deux établissements (clés distinctes) ; fail-closed hors labo si le secret manque
//! (comportement de `SecretBox::from_env`). La version de clé et la version de normalisation sont
//! stockées avec l'empreinte : changer l'une ou l'autre invalide les empreintes anciennes, qui sont
//! alors recalculées au prochain lot sans proposer d'écart (« première réception »). Un coffre
//! d'hébergeur (démarche D-16) pourra remplacer la dérivation sans changer ce contrat.

use unicode_normalization::UnicodeNormalization;
use uuid::Uuid;

/// Version de la normalisation : fait partie de l'empreinte.
pub const VERSION_NORMALISATION: i16 = 1;
/// Version de la clé : fait partie de la clé dérivée (rotation).
pub const VERSION_CLE: i16 = 1;

/// Règle de normalisation d'un champ avant empreinte.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Normalisation {
    /// NFC, espaces de bord retirés, espaces internes réduits à un seul.
    Texte,
    /// Comme `Texte`, sans tenir compte de la casse (noms et prénoms).
    Nom,
    /// Identifiant (INE, clé SIECLE…) : sans espaces, majuscules.
    Identifiant,
}

pub fn normaliser(regle: Normalisation, valeur: &str) -> String {
    let nfc: String = valeur.nfc().collect();
    match regle {
        Normalisation::Identifiant => nfc.split_whitespace().collect::<String>().to_uppercase(),
        Normalisation::Texte => nfc.split_whitespace().collect::<Vec<_>>().join(" "),
        Normalisation::Nom => nfc
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .to_lowercase(),
    }
}

/// Fonction de HMAC fournie par l'appelant : `(purpose, données) → hexadécimal`. Dans `ent-db` :
/// `|p, d| secret.hmac_hex(p, d).map_err(|e| e.to_string())`.
pub type FonctionHmac<'a> = &'a dyn Fn(&str, &[u8]) -> Result<String, String>;

/// Désignation d'un champ reçu.
#[derive(Debug, Clone, Copy)]
pub struct ChampSource<'a> {
    pub etablissement_id: Uuid,
    pub famille: &'a str,
    pub type_entite: &'a str,
    pub entite_id: Uuid,
    pub champ: &'a str,
}

/// Empreinte hexadécimale (64 caractères) de la valeur normalisée d'un champ. L'entité et le champ
/// entrent dans les données : deux champs de même valeur n'ont pas la même empreinte.
pub fn empreinte_champ(
    hmac: FonctionHmac<'_>,
    c: &ChampSource<'_>,
    regle: Normalisation,
    valeur: &str,
) -> Result<String, String> {
    let purpose = format!("echanges-source-v{VERSION_CLE}:{}", c.etablissement_id);
    let donnees = format!(
        "n{VERSION_NORMALISATION}\0{}\0{}\0{}\0{}\0{}",
        c.famille,
        c.type_entite,
        c.entite_id,
        c.champ,
        normaliser(regle, valeur)
    );
    hmac(&purpose, donnees.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// HMAC factice : renvoie purpose et données, pour vérifier ce qui entre dans l'empreinte.
    fn faux(p: &str, d: &[u8]) -> Result<String, String> {
        Ok(format!("{p}|{}", String::from_utf8_lossy(d)))
    }

    fn champ(etab: u128, champ: &'static str) -> ChampSource<'static> {
        ChampSource {
            etablissement_id: Uuid::from_u128(etab),
            famille: "siecle",
            type_entite: "eleve",
            entite_id: Uuid::from_u128(9),
            champ,
        }
    }

    #[test]
    fn normalisation_nfc_espaces_et_casse() {
        // « é » décomposé (e + accent combinant) devient « é » composé.
        assert_eq!(
            normaliser(Normalisation::Texte, "  Jean \t Éric  "),
            "Jean Éric"
        );
        assert_eq!(
            normaliser(Normalisation::Nom, " DUPONT   Léa "),
            "dupont léa"
        );
        assert_eq!(normaliser(Normalisation::Identifiant, " 12 ab 3 "), "12AB3");
        assert_eq!(
            normaliser(Normalisation::Nom, "Re\u{0301}my"),
            normaliser(Normalisation::Nom, "Rémy")
        );
    }

    #[test]
    fn la_cle_depend_de_l_etablissement_et_de_la_version() {
        let a = empreinte_champ(&faux, &champ(1, "nom"), Normalisation::Nom, "Dupont").unwrap();
        let b = empreinte_champ(&faux, &champ(2, "nom"), Normalisation::Nom, "Dupont").unwrap();
        assert_ne!(a, b);
        assert!(a.starts_with("echanges-source-v1:"));
        assert!(a.contains("\0n1\0") || a.contains("|n1\0"));
    }

    #[test]
    fn deux_champs_de_meme_valeur_ont_des_empreintes_differentes() {
        let a = empreinte_champ(&faux, &champ(1, "nom"), Normalisation::Nom, "Lea").unwrap();
        let b = empreinte_champ(&faux, &champ(1, "prenom"), Normalisation::Nom, "Lea").unwrap();
        assert_ne!(a, b);
    }

    #[test]
    fn une_difference_de_forme_sans_sens_ne_change_pas_l_empreinte() {
        let a = empreinte_champ(&faux, &champ(1, "nom"), Normalisation::Nom, "DUPONT  ").unwrap();
        let b = empreinte_champ(&faux, &champ(1, "nom"), Normalisation::Nom, "dupont").unwrap();
        assert_eq!(a, b);
    }

    #[test]
    fn l_erreur_du_hmac_remonte() {
        let r = empreinte_champ(
            &|_, _| Err("clé absente".into()),
            &champ(1, "nom"),
            Normalisation::Texte,
            "x",
        );
        assert_eq!(r.unwrap_err(), "clé absente");
    }
}
