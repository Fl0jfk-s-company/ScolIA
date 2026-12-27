//! Lecture d'une facture électronique **structurée** (socle 48, CG21) : UBL 2.1 (`Invoice`) et UN/CEFACT CII
//! (`CrossIndustryInvoice`, le XML d'un Factur-X). Aucune lecture d'image : les valeurs sont celles que l'émetteur a écrites.
//!
//! Logique pure, sans base ni réseau. Sécurité : taille bornée, UTF-8 obligatoire, aucune DTD (donc ni entité externe ni expansion),
//! profondeur et espaces de noms bornés par `xml_sur`, nombre de nœuds borné. Un fichier qui ne passe pas est refusé avec un motif qui
//! ne cite rien de son contenu. Seuls des champs précis sont lus ; tout le reste du document est ignoré (aucune instruction exécutée).
//!
//! Périmètre volontairement strict : euro seulement, pas d'avoir (saisie propre), montants décimaux lus sans flottant.

use roxmltree::{Document, Node, ParsingOptions};

/// Taille maximale d'un XML de facture (une facture de plusieurs centaines de lignes tient dans moins de 1 Mio).
pub const TAILLE_MAX: usize = 2 * 1024 * 1024;
const NOEUDS_MAX: u32 = 200_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Ubl,
    Cii,
}

/// Valeurs lues, toutes optionnelles : une facture structurée incomplète reste proposée, la personne complète.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FactureStructuree {
    pub format: Option<Format>,
    pub reference: Option<String>,
    /// `AAAA-MM-JJ`.
    pub date_facture: Option<String>,
    pub date_echeance: Option<String>,
    pub total_ht_centimes: Option<i64>,
    pub total_tva_centimes: Option<i64>,
    pub total_ttc_centimes: Option<i64>,
    /// SIREN (9 chiffres) du vendeur, déduit d'un SIREN ou d'un SIRET (schéma 0002).
    pub siren_vendeur: Option<String>,
    pub tva_intracom_vendeur: Option<String>,
    pub iban: Option<String>,
    pub numero_commande: Option<String>,
}

/// Le contenu ressemble-t-il à un XML de facture ? (Reconnaissance rapide avant tout autre traitement ; ne valide rien.)
pub fn ressemble(octets: &[u8]) -> bool {
    let debut = &octets[..octets.len().min(4096)];
    let t = String::from_utf8_lossy(debut);
    let t = t.trim_start_matches('\u{feff}').trim_start();
    if !t.starts_with('<') {
        return false;
    }
    t.contains("CrossIndustryInvoice") || t.contains("<Invoice") || t.contains(":Invoice") || t.contains("CreditNote")
}

fn local<'a>(n: &Node<'a, '_>) -> &'a str {
    n.tag_name().name()
}

fn enfant<'a, 'i>(n: Node<'a, 'i>, nom: &str) -> Option<Node<'a, 'i>> {
    n.children().find(|c| c.is_element() && local(c) == nom)
}

/// Descend un chemin de noms locaux depuis `n`.
fn chemin<'a, 'i>(n: Node<'a, 'i>, noms: &[&str]) -> Option<Node<'a, 'i>> {
    noms.iter().try_fold(n, |cur, nom| enfant(cur, nom))
}

fn texte(n: Option<Node<'_, '_>>) -> Option<String> {
    // Espaces et retours à la ligne internes ramenés à une espace : une valeur tient sur une ligne.
    let t = n?.text()?.split_whitespace().collect::<Vec<_>>().join(" ");
    (!t.is_empty() && t.chars().count() <= 200 && !t.chars().any(char::is_control)).then_some(t)
}

/// `1234.56` → 123456 ; refuse signe, notation scientifique, plus de deux décimales significatives, montants > 10^11 centimes.
pub fn centimes(s: &str) -> Option<i64> {
    let s = s.trim();
    let (entier, dec) = s.split_once('.').unwrap_or((s, ""));
    if entier.is_empty() || entier.len() > 11 || !entier.bytes().all(|b| b.is_ascii_digit()) || !dec.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let dec = dec.trim_end_matches('0');
    if dec.len() > 2 {
        return None;
    }
    let e: i64 = entier.parse().ok()?;
    let d: i64 = format!("{dec:0<2}").parse().ok()?;
    Some(e * 100 + d)
}

fn montant(n: Option<Node<'_, '_>>) -> Option<i64> {
    texte(n).and_then(|t| centimes(&t))
}

/// `20261231` (CII, format 102) ou `2026-12-31` (UBL) → `2026-12-31`, jour réel seulement.
fn date_iso(s: &str) -> Option<String> {
    let s = s.trim();
    let (a, m, j) = if s.len() == 8 && s.bytes().all(|b| b.is_ascii_digit()) {
        (&s[0..4], &s[4..6], &s[6..8])
    } else if s.len() == 10 && s.as_bytes()[4] == b'-' && s.as_bytes()[7] == b'-' {
        (&s[0..4], &s[5..7], &s[8..10])
    } else {
        return None;
    };
    let (a, m, j): (i32, u32, u32) = (a.parse().ok()?, m.parse().ok()?, j.parse().ok()?);
    chrono::NaiveDate::from_ymd_opt(a, m, j).map(|d| d.format("%Y-%m-%d").to_string())
}

fn siren_de(identifiant: &str) -> Option<String> {
    let c: String = identifiant.chars().filter(|c| !c.is_whitespace()).collect();
    ((c.len() == 9 || c.len() == 14) && c.bytes().all(|b| b.is_ascii_digit())).then(|| c[..9].to_string())
}

/// Lit une facture UBL ou CII. `Err` : motif de refus sans contenu.
pub fn lire(octets: &[u8]) -> Result<FactureStructuree, &'static str> {
    if octets.len() > TAILLE_MAX {
        return Err("fichier trop volumineux pour une facture électronique");
    }
    let xml = std::str::from_utf8(octets).map_err(|_| "le XML n'est pas de l'UTF-8")?;
    let xml = xml.trim_start_matches('\u{feff}');
    crate::xml_sur::verifier_forme(xml)?;
    let doc = Document::parse_with_options(xml, ParsingOptions { allow_dtd: false, nodes_limit: NOEUDS_MAX }).map_err(|_| "XML invalide")?;
    let racine = doc.root_element();
    match local(&racine) {
        "Invoice" => lire_ubl(racine),
        "CrossIndustryInvoice" => lire_cii(racine),
        "CreditNote" => Err("avoir électronique : à saisir dans les avoirs fournisseur"),
        _ => Err("ce XML n'est pas une facture UBL ou CII"),
    }
}

/// Refus d'après le code de type du document (liste UNTDID 1001 de la norme EN 16931) : un avoir n'est jamais lu comme une facture.
fn refuser_type(code: Option<String>) -> Result<(), &'static str> {
    match code.as_deref() {
        Some("81" | "83" | "261" | "262" | "296" | "308" | "381" | "396" | "420" | "458" | "502" | "503" | "532") => {
            Err("avoir électronique : à saisir dans les avoirs fournisseur")
        }
        Some("384") => Err("facture rectificative électronique : à saisir"),
        _ => Ok(()),
    }
}

/// Premier montant en euro parmi des nœuds répétés (la TVA peut être donnée aussi dans une autre devise).
fn montant_euro<'a, 'i: 'a>(noeuds: impl Iterator<Item = Node<'a, 'i>>) -> Option<i64> {
    noeuds.filter(|n| n.attribute("currencyID").is_none_or(|d| d.eq_ignore_ascii_case("EUR"))).find_map(|n| montant(Some(n)))
}

fn enfants<'a, 'i: 'a>(n: Option<Node<'a, 'i>>, nom: &'static str) -> impl Iterator<Item = Node<'a, 'i>> {
    n.into_iter().flat_map(|n| n.children()).filter(move |c| c.is_element() && local(c) == nom)
}

fn devise_euro(n: Option<Node<'_, '_>>) -> bool {
    n.and_then(|n| n.text()).is_none_or(|d| d.trim().eq_ignore_ascii_case("EUR"))
}

fn lire_ubl(r: Node<'_, '_>) -> Result<FactureStructuree, &'static str> {
    if !devise_euro(enfant(r, "DocumentCurrencyCode")) {
        return Err("facture dans une autre devise que l'euro : à saisir");
    }
    refuser_type(texte(enfant(r, "InvoiceTypeCode")))?;
    let mut f = FactureStructuree { format: Some(Format::Ubl), ..Default::default() };
    f.reference = texte(enfant(r, "ID"));
    f.date_facture = texte(enfant(r, "IssueDate")).and_then(|d| date_iso(&d));
    f.date_echeance = texte(enfant(r, "DueDate")).and_then(|d| date_iso(&d));
    let total = enfant(r, "LegalMonetaryTotal");
    f.total_ht_centimes = montant(total.and_then(|t| enfant(t, "TaxExclusiveAmount")));
    f.total_ttc_centimes = montant(total.and_then(|t| enfant(t, "TaxInclusiveAmount")));
    f.total_tva_centimes = montant_euro(enfants(Some(r), "TaxTotal").filter_map(|t| enfant(t, "TaxAmount")));
    f.numero_commande = texte(chemin(r, &["OrderReference", "ID"]));
    if let Some(vendeur) = chemin(r, &["AccountingSupplierParty", "Party"]) {
        for id in vendeur.children().filter(|c| c.is_element() && local(c) == "PartyIdentification") {
            if let Some(i) = enfant(id, "ID") {
                if i.attribute("schemeID").is_none_or(|s| s == "0002") && f.siren_vendeur.is_none() {
                    f.siren_vendeur = texte(Some(i)).and_then(|t| siren_de(&t));
                }
            }
        }
        if f.siren_vendeur.is_none() {
            f.siren_vendeur = texte(chemin(vendeur, &["PartyLegalEntity", "CompanyID"])).and_then(|t| siren_de(&t));
        }
        f.tva_intracom_vendeur = texte(chemin(vendeur, &["PartyTaxScheme", "CompanyID"]));
    }
    f.iban = enfants(Some(r), "PaymentMeans").find_map(|p| texte(chemin(p, &["PayeeFinancialAccount", "ID"]))).map(|i| i.split_whitespace().collect());
    if f.date_echeance.is_none() {
        f.date_echeance = texte(chemin(r, &["PaymentMeans", "PaymentDueDate"])).and_then(|d| date_iso(&d));
    }
    Ok(f)
}

fn lire_cii(r: Node<'_, '_>) -> Result<FactureStructuree, &'static str> {
    let mut f = FactureStructuree { format: Some(Format::Cii), ..Default::default() };
    let doc = enfant(r, "ExchangedDocument");
    refuser_type(texte(doc.and_then(|d| enfant(d, "TypeCode"))))?;
    f.reference = texte(doc.and_then(|d| enfant(d, "ID")));
    f.date_facture = texte(doc.and_then(|d| chemin(d, &["IssueDateTime", "DateTimeString"]))).and_then(|d| date_iso(&d));
    let Some(trans) = enfant(r, "SupplyChainTradeTransaction") else {
        return Ok(f);
    };
    if let Some(acc) = enfant(trans, "ApplicableHeaderTradeAgreement") {
        f.numero_commande = texte(chemin(acc, &["BuyerOrderReferencedDocument", "IssuerAssignedID"]));
        if let Some(v) = enfant(acc, "SellerTradeParty") {
            f.siren_vendeur = texte(chemin(v, &["SpecifiedLegalOrganization", "ID"])).and_then(|t| siren_de(&t));
            for e in v.children().filter(|c| c.is_element() && local(c) == "SpecifiedTaxRegistration") {
                if let Some(i) = enfant(e, "ID") {
                    if i.attribute("schemeID").is_none_or(|s| s == "VA") && f.tva_intracom_vendeur.is_none() {
                        f.tva_intracom_vendeur = texte(Some(i));
                    }
                }
            }
        }
    }
    if let Some(reg) = enfant(trans, "ApplicableHeaderTradeSettlement") {
        if !devise_euro(enfant(reg, "InvoiceCurrencyCode")) {
            return Err("facture dans une autre devise que l'euro : à saisir");
        }
        let m = enfant(reg, "SpecifiedTradeSettlementHeaderMonetarySummation");
        f.total_ht_centimes = montant(m.and_then(|m| enfant(m, "TaxBasisTotalAmount")));
        f.total_tva_centimes = montant_euro(enfants(m, "TaxTotalAmount"));
        f.total_ttc_centimes = montant(m.and_then(|m| enfant(m, "GrandTotalAmount")));
        f.date_echeance = texte(chemin(reg, &["SpecifiedTradePaymentTerms", "DueDateDateTime", "DateTimeString"])).and_then(|d| date_iso(&d));
        f.iban = enfants(Some(reg), "SpecifiedTradeSettlementPaymentMeans")
            .find_map(|p| texte(chemin(p, &["PayeePartyCreditorFinancialAccount", "IBANID"])))
            .map(|i| i.split_whitespace().collect());
    }
    Ok(f)
}

#[cfg(test)]
mod tests {
    use super::*;

    const UBL: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<Invoice xmlns="urn:oasis:names:specification:ubl:schema:xsd:Invoice-2" xmlns:cbc="urn:oasis:names:specification:ubl:schema:xsd:CommonBasicComponents-2" xmlns:cac="urn:oasis:names:specification:ubl:schema:xsd:CommonAggregateComponents-2">
  <cbc:ID>F-2026-0042</cbc:ID><cbc:IssueDate>2026-11-03</cbc:IssueDate><cbc:DueDate>2026-12-03</cbc:DueDate>
  <cbc:InvoiceTypeCode>380</cbc:InvoiceTypeCode><cbc:DocumentCurrencyCode>EUR</cbc:DocumentCurrencyCode>
  <cac:OrderReference><cbc:ID>CMD-2026-00017</cbc:ID></cac:OrderReference>
  <cac:AccountingSupplierParty><cac:Party>
    <cac:PartyIdentification><cbc:ID schemeID="0002">73282932100012</cbc:ID></cac:PartyIdentification>
    <cac:PartyTaxScheme><cbc:CompanyID>FR40732829321</cbc:CompanyID></cac:PartyTaxScheme>
  </cac:Party></cac:AccountingSupplierParty>
  <cac:PaymentMeans><cac:PayeeFinancialAccount><cbc:ID>FR14 2004 1010 0505 0001 3M02 606</cbc:ID></cac:PayeeFinancialAccount></cac:PaymentMeans>
  <cac:TaxTotal><cbc:TaxAmount currencyID="EUR">25.00</cbc:TaxAmount></cac:TaxTotal>
  <cac:LegalMonetaryTotal><cbc:TaxExclusiveAmount currencyID="EUR">125.00</cbc:TaxExclusiveAmount><cbc:TaxInclusiveAmount currencyID="EUR">150.00</cbc:TaxInclusiveAmount></cac:LegalMonetaryTotal>
</Invoice>"#;

    const CII: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<rsm:CrossIndustryInvoice xmlns:rsm="urn:un:unece:uncefact:data:standard:CrossIndustryInvoice:100" xmlns:ram="urn:un:unece:uncefact:data:standard:ReusableAggregateBusinessInformationEntity:100" xmlns:udt="urn:un:unece:uncefact:data:standard:UnqualifiedDataType:100">
  <rsm:ExchangedDocument><ram:ID>FA-9</ram:ID><ram:TypeCode>380</ram:TypeCode><ram:IssueDateTime><udt:DateTimeString format="102">20261103</udt:DateTimeString></ram:IssueDateTime></rsm:ExchangedDocument>
  <rsm:SupplyChainTradeTransaction>
    <ram:ApplicableHeaderTradeAgreement>
      <ram:SellerTradeParty><ram:SpecifiedLegalOrganization><ram:ID schemeID="0002">732829321</ram:ID></ram:SpecifiedLegalOrganization>
        <ram:SpecifiedTaxRegistration><ram:ID schemeID="VA">FR40732829321</ram:ID></ram:SpecifiedTaxRegistration></ram:SellerTradeParty>
      <ram:BuyerOrderReferencedDocument><ram:IssuerAssignedID>CMD-2026-00017</ram:IssuerAssignedID></ram:BuyerOrderReferencedDocument>
    </ram:ApplicableHeaderTradeAgreement>
    <ram:ApplicableHeaderTradeSettlement><ram:InvoiceCurrencyCode>EUR</ram:InvoiceCurrencyCode>
      <ram:SpecifiedTradeSettlementPaymentMeans><ram:PayeePartyCreditorFinancialAccount><ram:IBANID>FR1420041010050500013M02606</ram:IBANID></ram:PayeePartyCreditorFinancialAccount></ram:SpecifiedTradeSettlementPaymentMeans>
      <ram:SpecifiedTradePaymentTerms><ram:DueDateDateTime><udt:DateTimeString format="102">20261203</udt:DateTimeString></ram:DueDateDateTime></ram:SpecifiedTradePaymentTerms>
      <ram:SpecifiedTradeSettlementHeaderMonetarySummation><ram:TaxBasisTotalAmount>125.00</ram:TaxBasisTotalAmount><ram:TaxTotalAmount currencyID="EUR">25.00</ram:TaxTotalAmount><ram:GrandTotalAmount>150.00</ram:GrandTotalAmount></ram:SpecifiedTradeSettlementHeaderMonetarySummation>
    </ram:ApplicableHeaderTradeSettlement>
  </rsm:SupplyChainTradeTransaction>
</rsm:CrossIndustryInvoice>"#;

    fn attendu(format: Format) -> FactureStructuree {
        FactureStructuree {
            format: Some(format),
            reference: Some(if format == Format::Ubl { "F-2026-0042" } else { "FA-9" }.into()),
            date_facture: Some("2026-11-03".into()),
            date_echeance: Some("2026-12-03".into()),
            total_ht_centimes: Some(12_500),
            total_tva_centimes: Some(2_500),
            total_ttc_centimes: Some(15_000),
            siren_vendeur: Some("732829321".into()),
            tva_intracom_vendeur: Some("FR40732829321".into()),
            iban: Some("FR1420041010050500013M02606".into()),
            numero_commande: Some("CMD-2026-00017".into()),
        }
    }

    #[test]
    fn ubl_et_cii_donnent_les_memes_valeurs() {
        assert_eq!(lire(UBL.as_bytes()).unwrap(), attendu(Format::Ubl));
        assert_eq!(lire(CII.as_bytes()).unwrap(), attendu(Format::Cii));
    }

    #[test]
    fn reconnaissance_rapide() {
        assert!(ressemble(UBL.as_bytes()) && ressemble(CII.as_bytes()));
        assert!(!ressemble(b"%PDF-1.7 ...") && !ressemble(b"<html><body>Invoice</body></html>") && !ressemble(b"hello"));
    }

    #[test]
    fn montants_sans_flottant() {
        assert_eq!(centimes("1234.56"), Some(123_456));
        assert_eq!(centimes("12"), Some(1_200));
        assert_eq!(centimes("12.5"), Some(1_250));
        assert_eq!(centimes("12.500"), Some(1_250));
        assert_eq!(centimes("12.505"), None);
        assert_eq!(centimes("-5.00"), None);
        assert_eq!(centimes("1e3"), None);
        assert_eq!(centimes(""), None);
        assert_eq!(centimes("123456789012.00"), None);
    }

    #[test]
    fn refus_sans_citer_le_contenu() {
        // DTD / entités : refusées avant l'analyseur.
        let piege = r#"<?xml version="1.0"?><!DOCTYPE x [<!ENTITY a "aaaa"><!ENTITY b "&a;&a;&a;&a;">]><Invoice>&b;</Invoice>"#;
        assert!(lire(piege.as_bytes()).is_err());
        let externe = r#"<?xml version="1.0"?><!DOCTYPE x [<!ENTITY e SYSTEM "file:///etc/passwd">]><Invoice><ID>&e;</ID></Invoice>"#;
        assert!(lire(externe.as_bytes()).is_err());
        // Trop gros, pas de l'UTF-8, pas une facture, XML cassé, trop profond.
        assert!(lire(&vec![b' '; TAILLE_MAX + 1]).is_err());
        assert!(lire(&[0xff, 0xfe, b'<']).is_err());
        assert!(lire(b"<html/>").is_err());
        assert!(lire(b"<Invoice><ID>1</Invoice>").is_err());
        let profond = format!("<Invoice>{}{}</Invoice>", "<a>".repeat(200), "</a>".repeat(200));
        assert!(lire(profond.as_bytes()).is_err());
    }

    #[test]
    fn avoir_et_devise_etrangere_sont_refuses() {
        assert_eq!(lire(UBL.replace(">380<", ">381<").as_bytes()), Err("avoir électronique : à saisir dans les avoirs fournisseur"));
        assert!(lire(UBL.replace("<cbc:DocumentCurrencyCode>EUR", "<cbc:DocumentCurrencyCode>USD").as_bytes()).is_err());
        assert!(lire(CII.replace("<ram:TypeCode>380", "<ram:TypeCode>381").as_bytes()).is_err());
        assert!(lire(b"<CreditNote/>").is_err());
        for code in ["261", "396", "503"] {
            assert!(lire(UBL.replace(">380<", &format!(">{code}<")).as_bytes()).is_err(), "{code}");
        }
        assert!(lire(UBL.replace(">380<", ">384<").as_bytes()).is_err_and(|m| m.contains("rectificative")));
    }

    #[test]
    fn valeurs_sur_une_ligne_et_montants_en_euro() {
        let x = UBL.replace("F-2026-0042", "F-1\n iban=FR00");
        assert_eq!(lire(x.as_bytes()).unwrap().reference.as_deref(), Some("F-1 iban=FR00"));
        // TVA donnée d'abord en dollars, et un moyen de paiement sans compte avant celui qui porte l'IBAN.
        let x = UBL
            .replace("<cac:TaxTotal>", r#"<cac:TaxTotal><cbc:TaxAmount currencyID="USD">27.00</cbc:TaxAmount></cac:TaxTotal><cac:TaxTotal>"#)
            .replace("<cac:PaymentMeans>", "<cac:PaymentMeans><cbc:PaymentMeansCode>10</cbc:PaymentMeansCode></cac:PaymentMeans><cac:PaymentMeans>");
        assert_eq!(lire(x.as_bytes()).unwrap(), attendu(Format::Ubl));
        let x = CII.replace("<ram:TaxTotalAmount", r#"<ram:TaxTotalAmount currencyID="USD">27.00</ram:TaxTotalAmount><ram:TaxTotalAmount"#);
        assert_eq!(lire(x.as_bytes()).unwrap(), attendu(Format::Cii));
    }

    #[test]
    fn facture_incomplete_reste_lisible() {
        let f = lire(b"<Invoice><ID>X1</ID><IssueDate>2026-02-30</IssueDate></Invoice>").unwrap();
        assert_eq!(f.reference.as_deref(), Some("X1"));
        assert_eq!(f.date_facture, None, "une date impossible n'est pas proposée");
        assert_eq!(f.total_ttc_centimes, None);
    }
}
