//! pain.002 (compte rendu de la banque sur une remise de prélèvements) : les transactions **refusées** avec leur motif.
//! Les transactions acceptées ou en attente sont seulement comptées.

use super::xml::{lire as lire_xml, Noeud};
use super::{ErreurReleve, LIGNES_MAX, TAILLE_MAX};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RejetLu {
    /// Référence de bout en bout donnée par nous à la remise.
    pub end_to_end_id: String,
    /// Code de motif de la banque (AC04, MD01…).
    pub code: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CompteRendu {
    pub rejets: Vec<RejetLu>,
    /// Transactions citées sans être refusées.
    pub autres: usize,
}

fn code_motif(n: &Noeud) -> Option<String> {
    n.enfants_nommes("StsRsnInf")
        .find_map(|s| s.texte_chemin("Rsn/Cd").or_else(|| s.texte_chemin("Rsn/Prtry")))
        .map(|c| c.trim().chars().take(35).collect())
}

pub fn lire_pain002(contenu: &str) -> Result<CompteRendu, ErreurReleve> {
    if contenu.len() > TAILLE_MAX {
        return Err(ErreurReleve::Taille);
    }
    let racine = lire_xml(contenu)?;
    if racine.nom != "Document" {
        return Err(ErreurReleve::Format("racine « Document » attendue"));
    }
    let corps = racine
        .enfant("CstmrPmtStsRpt")
        .ok_or(ErreurReleve::Format("ce n'est pas un compte rendu de remise (pain.002)"))?;
    let mut cr = CompteRendu::default();
    for lot in corps.enfants_nommes("OrgnlPmtInfAndSts") {
        for tx in lot.enfants_nommes("TxInfAndSts") {
            // Un statut absent au niveau de la transaction hérite de celui du lot.
            let statut = tx.texte_chemin("TxSts").or_else(|| lot.texte_chemin("PmtInfSts")).map(str::trim);
            if statut != Some("RJCT") {
                cr.autres += 1;
                continue;
            }
            let id = tx
                .texte_chemin("OrgnlEndToEndId")
                .map(str::trim)
                .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("NOTPROVIDED"))
                .ok_or(ErreurReleve::Format("transaction refusée sans référence de bout en bout"))?;
            let code = code_motif(tx)
                .or_else(|| code_motif(lot))
                .ok_or(ErreurReleve::Format("transaction refusée sans code de motif"))?;
            cr.rejets.push(RejetLu { end_to_end_id: id.chars().take(35).collect(), code });
            if cr.rejets.len() > LIGNES_MAX {
                return Err(ErreurReleve::Format("trop de lignes"));
            }
        }
    }
    // Un refus de toute la remise (ou d'un lot) sans détail ne doit pas passer pour « rien à traiter ».
    let refus_global = corps.texte_chemin("OrgnlGrpInfAndSts/GrpSts").map(str::trim) == Some("RJCT")
        || corps.enfants_nommes("OrgnlPmtInfAndSts").any(|l| {
            l.texte_chemin("PmtInfSts").map(str::trim) == Some("RJCT") && l.enfants_nommes("TxInfAndSts").next().is_none()
        });
    if refus_global && cr.rejets.is_empty() {
        return Err(ErreurReleve::Format(
            "la banque refuse la remise entière sans détailler les prélèvements : corriger la remise et la redéposer",
        ));
    }
    Ok(cr)
}

#[cfg(test)]
mod tests {
    use super::*;

    const DOC: &str = r#"<?xml version="1.0"?><Document xmlns="urn:iso:std:iso:20022:tech:xsd:pain.002.001.03"><CstmrPmtStsRpt>
<OrgnlGrpInfAndSts><OrgnlMsgId>M1</OrgnlMsgId></OrgnlGrpInfAndSts>
<OrgnlPmtInfAndSts><OrgnlPmtInfId>L1</OrgnlPmtInfId>
<TxInfAndSts><OrgnlEndToEndId>E2E-1</OrgnlEndToEndId><TxSts>RJCT</TxSts><StsRsnInf><Rsn><Cd>AC04</Cd></Rsn></StsRsnInf></TxInfAndSts>
<TxInfAndSts><OrgnlEndToEndId>E2E-2</OrgnlEndToEndId><TxSts>ACCP</TxSts></TxInfAndSts>
</OrgnlPmtInfAndSts></CstmrPmtStsRpt></Document>"#;

    #[test]
    fn seuls_les_refus_sont_releves() {
        let cr = lire_pain002(DOC).unwrap();
        assert_eq!(cr.rejets, vec![RejetLu { end_to_end_id: "E2E-1".into(), code: "AC04".into() }]);
        assert_eq!(cr.autres, 1);
    }

    #[test]
    fn un_refus_global_sans_detail_est_signale() {
        let d = r#"<Document><CstmrPmtStsRpt><OrgnlGrpInfAndSts><GrpSts>RJCT</GrpSts></OrgnlGrpInfAndSts></CstmrPmtStsRpt></Document>"#;
        assert!(lire_pain002(d).is_err());
        assert!(lire_pain002("<Document><BkToCstmrStmt/></Document>").is_err());
    }
}
