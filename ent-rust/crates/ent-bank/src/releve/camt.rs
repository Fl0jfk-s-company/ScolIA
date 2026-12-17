//! camt.053 (relevé de compte) et camt.054 (avis de débit / crédit) → [`ReleveLu`].
//!
//! Une `Ntry` donne une ligne, ou une ligne par `TxDtls` quand la banque détaille un lot (chaque détail porte alors son
//! montant). Les écritures non comptabilisées (`Sts` autre que `BOOK`) sont ignorées dans un camt.053 (relevé de
//! comptes : seul le comptabilisé fait foi) mais conservées dans un camt.054 (avis).

use super::xml::{lire as lire_xml, Noeud};
use super::{iban_normalise, parse_montant, ErreurReleve, FormatReleve, LigneReleve, ReleveLu, LIGNES_MAX};
use chrono::NaiveDate;

fn date(s: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(s.get(..10)?, "%Y-%m-%d").ok()
}

/// Date d'un nœud `Dt` (date seule) ou `DtTm` (date et heure) : on garde le jour du document (fuseau de la banque).
fn date_de(n: &Noeud, chemin: &str) -> Option<NaiveDate> {
    let c = n.chemin(chemin)?;
    c.texte_chemin("Dt").or_else(|| c.texte_chemin("DtTm")).and_then(date)
}

fn montant_eur(n: &Noeud) -> Result<i64, ErreurReleve> {
    if n.attr("Ccy").map(|c| c != "EUR").unwrap_or(false) {
        return Err(ErreurReleve::Format("devise autre que l'euro"));
    }
    let m = parse_montant(n.texte.trim(), '.').ok_or(ErreurReleve::Format("montant illisible"))?;
    Ok(m)
}

fn signe(ind: Option<&str>) -> Result<i64, ErreurReleve> {
    match ind {
        Some("CRDT") => Ok(1),
        Some("DBIT") => Ok(-1),
        _ => Err(ErreurReleve::Format("sens du mouvement (CdtDbtInd) absent")),
    }
}

fn nettoyer(s: &str, max: usize) -> String {
    let t: String = s.split_whitespace().collect::<Vec<_>>().join(" ");
    t.chars().take(max).collect()
}

fn code_banque(e: &Noeud) -> Option<String> {
    let d = e.chemin("BkTxCd/Domn")?;
    let dom = d.texte_chemin("Cd")?;
    let fam = d.texte_chemin("Fmly/Cd").unwrap_or("");
    let sous = d.texte_chemin("Fmly/SubFmlyCd").unwrap_or("");
    Some(format!("{dom}-{fam}-{sous}"))
}

struct Detail<'a> {
    n: Option<&'a Noeud>,
}

fn e2e(d: &Noeud) -> Option<String> {
    let v = d.texte_chemin("Refs/EndToEndId")?;
    if v.eq_ignore_ascii_case("NOTPROVIDED") {
        None
    } else {
        Some(nettoyer(v, 35))
    }
}

fn ligne_de(
    rang: i32,
    entree: &Noeud,
    detail: Detail<'_>,
    montant_abs: i64,
    sens: i64,
    jour: NaiveDate,
    valeur: Option<NaiveDate>,
) -> LigneReleve {
    let d = detail.n;
    let mut libelle_parts: Vec<String> = Vec::new();
    if let Some(d) = d {
        if let Some(r) = d.chemin("RmtInf") {
            for u in r.enfants_nommes("Ustrd") {
                let t = nettoyer(&u.texte, 140);
                if !t.is_empty() {
                    libelle_parts.push(t);
                }
            }
        }
        if let Some(t) = d.texte_chemin("AddtlTxInf") {
            libelle_parts.push(nettoyer(t, 200));
        }
    }
    if libelle_parts.is_empty() {
        if let Some(t) = entree.texte_chemin("AddtlNtryInf") {
            libelle_parts.push(nettoyer(t, 200));
        }
    }
    let reference = d
        .and_then(|d| d.texte_chemin("RmtInf/Strd/CdtrRefInf/Ref"))
        .or_else(|| entree.texte_chemin("AcctSvcrRef"))
        .map(|r| nettoyer(r, 140));
    // Contrepartie : pour un crédit, le donneur d'ordre (Dbtr) ; pour un débit, le bénéficiaire (Cdtr).
    let cle = if sens > 0 { "Dbtr" } else { "Cdtr" };
    let contrepartie = d
        .and_then(|d| d.texte_chemin(&format!("RltdPties/{cle}/Nm")).or_else(|| d.texte_chemin(&format!("RltdPties/{cle}/Pty/Nm"))))
        .map(|s| nettoyer(s, 140));
    let motif = d.and_then(|d| d.texte_chemin("RtrInf/Rsn/Cd").or_else(|| d.texte_chemin("RtrInf/Rsn/Prtry")));
    let retour = entree.texte_chemin("RvslInd") == Some("true") || motif.is_some();
    LigneReleve {
        rang,
        date_operation: jour,
        date_valeur: valeur,
        montant_centimes: sens * montant_abs,
        libelle: nettoyer(&libelle_parts.join(" "), 500),
        reference,
        end_to_end_id: d.and_then(e2e),
        contrepartie_nom: contrepartie,
        code_banque: code_banque(entree),
        retour,
        motif_retour: motif.map(|m| nettoyer(m, 35)),
    }
}

fn solde(bal: &Noeud) -> Result<(String, i64), ErreurReleve> {
    let code = bal
        .texte_chemin("Tp/CdOrPrtry/Cd")
        .ok_or(ErreurReleve::Format("type de solde absent"))?
        .to_string();
    let amt = bal.enfant("Amt").ok_or(ErreurReleve::Format("montant de solde absent"))?;
    let m = montant_eur(amt)? * signe(bal.texte_chemin("CdtDbtInd"))?;
    Ok((code, m))
}

fn lire_bloc(bloc: &Noeud, format: FormatReleve) -> Result<ReleveLu, ErreurReleve> {
    let est_053 = format == FormatReleve::Camt053;
    let numero = bloc
        .texte_chemin("ElctrncSeqNb")
        .or_else(|| bloc.texte_chemin("LglSeqNb"))
        .or_else(|| bloc.texte_chemin("Id"))
        .map(|s| nettoyer(s, 60));
    let compte = bloc.texte_chemin("Acct/Id/IBAN").map(iban_normalise);
    let (mut ouverture, mut cloture) = (None, None);
    for b in bloc.enfants_nommes("Bal") {
        let (code, m) = solde(b)?;
        match code.as_str() {
            "OPBD" | "PRCD" => ouverture = Some(m),
            "CLBD" => cloture = Some(m),
            _ => {}
        }
    }
    let mut lignes: Vec<LigneReleve> = Vec::new();
    let mut rang = 0i32;
    for e in bloc.enfants_nommes("Ntry") {
        let statut = e.texte_chemin("Sts").or_else(|| e.texte_chemin("Sts/Cd")).unwrap_or("BOOK");
        // Jamais d'effet sur une écriture non comptabilisée (PDNG, INFO) : elle reste révocable, y compris en 054.
        if statut != "BOOK" {
            continue;
        }
        let sens = signe(e.texte_chemin("CdtDbtInd"))?;
        let jour = date_de(e, "BookgDt")
            .or_else(|| date_de(e, "ValDt"))
            .ok_or(ErreurReleve::Format("date de comptabilisation absente"))?;
        let valeur = date_de(e, "ValDt");
        let montant = montant_eur(e.enfant("Amt").ok_or(ErreurReleve::Format("montant d'écriture absent"))?)?;
        if montant == 0 {
            return Err(ErreurReleve::Format("montant nul"));
        }
        let details: Vec<&Noeud> = e.chemin("NtryDtls").map(|n| n.enfants_nommes("TxDtls").collect()).unwrap_or_default();
        // Détail par transaction seulement si chaque détail porte son montant et que la somme retombe sur l'écriture.
        let montants: Vec<Option<i64>> = details
            .iter()
            .map(|d| d.chemin("AmtDtls/TxAmt/Amt").and_then(|a| montant_eur(a).ok()))
            .collect();
        let eclate = details.len() > 1 && montants.iter().all(Option::is_some) && montants.iter().flatten().sum::<i64>() == montant;
        if eclate {
            for (d, m) in details.iter().zip(montants.iter().flatten()) {
                rang += 1;
                lignes.push(ligne_de(rang, e, Detail { n: Some(d) }, *m, sens, jour, valeur));
            }
        } else {
            rang += 1;
            let d = if details.len() == 1 { Some(details[0]) } else { None };
            lignes.push(ligne_de(rang, e, Detail { n: d }, montant, sens, jour, valeur));
        }
        if lignes.len() > LIGNES_MAX {
            return Err(ErreurReleve::Format("trop de lignes"));
        }
    }
    // Un relevé de comptes (053) dont les soldes ne bouclent pas est tronqué ou altéré : refus en entier.
    if est_053 {
        if let (Some(o), Some(c)) = (ouverture, cloture) {
            let somme: i64 = lignes.iter().map(|l| l.montant_centimes).sum();
            if o + somme != c {
                return Err(ErreurReleve::Incoherent("solde d'ouverture + mouvements ≠ solde de clôture"));
            }
        }
    }
    if lignes.is_empty() {
        return Err(ErreurReleve::Vide);
    }
    let du_decl = bloc.texte_chemin("FrToDt/FrDtTm").and_then(date);
    let au_decl = bloc.texte_chemin("FrToDt/ToDtTm").and_then(date);
    let min = lignes.iter().map(|l| l.date_operation).min().expect("au moins une ligne");
    let max = lignes.iter().map(|l| l.date_operation).max().expect("au moins une ligne");
    Ok(ReleveLu {
        format,
        numero,
        compte_iban: compte,
        du: du_decl.map(|d| d.min(min)).unwrap_or(min),
        au: au_decl.map(|d| d.max(max)).unwrap_or(max),
        solde_ouverture_centimes: ouverture,
        solde_cloture_centimes: cloture,
        lignes,
    })
}

/// Lit un document camt.053 ou camt.054.
pub fn lire(contenu: &str) -> Result<Vec<ReleveLu>, ErreurReleve> {
    let racine = lire_xml(contenu)?;
    if racine.nom != "Document" {
        return Err(ErreurReleve::Format("racine « Document » attendue"));
    }
    let (corps, format, bloc) = if let Some(c) = racine.enfant("BkToCstmrStmt") {
        (c, FormatReleve::Camt053, "Stmt")
    } else if let Some(c) = racine.enfant("BkToCstmrDbtCdtNtfctn") {
        (c, FormatReleve::Camt054, "Ntfctn")
    } else {
        return Err(ErreurReleve::Format("ni camt.053 ni camt.054"));
    };
    let blocs: Vec<&Noeud> = corps.enfants_nommes(bloc).collect();
    if blocs.is_empty() {
        return Err(ErreurReleve::Vide);
    }
    blocs.into_iter().map(|b| lire_bloc(b, format)).collect()
}

#[cfg(test)]
pub(crate) const CAMT053_EXEMPLE: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<Document xmlns="urn:iso:std:iso:20022:tech:xsd:camt.053.001.08">
 <BkToCstmrStmt>
  <GrpHdr><MsgId>M1</MsgId><CreDtTm>2026-09-30T20:00:00</CreDtTm></GrpHdr>
  <Stmt>
   <Id>STMT-2026-09-30</Id><ElctrncSeqNb>42</ElctrncSeqNb>
   <FrToDt><FrDtTm>2026-09-01T00:00:00</FrDtTm><ToDtTm>2026-09-30T23:59:59</ToDtTm></FrToDt>
   <Acct><Id><IBAN>FR14 2004 1010 0505 0001 3M02 606</IBAN></Id></Acct>
   <Bal><Tp><CdOrPrtry><Cd>OPBD</Cd></CdOrPrtry></Tp><Amt Ccy="EUR">1000.00</Amt><CdtDbtInd>CRDT</CdtDbtInd><Dt><Dt>2026-09-01</Dt></Dt></Bal>
   <Bal><Tp><CdOrPrtry><Cd>CLBD</Cd></CdOrPrtry></Tp><Amt Ccy="EUR">1182.50</Amt><CdtDbtInd>CRDT</CdtDbtInd><Dt><Dt>2026-09-30</Dt></Dt></Bal>
   <Ntry>
    <Amt Ccy="EUR">80.00</Amt><CdtDbtInd>CRDT</CdtDbtInd><Sts>BOOK</Sts>
    <BookgDt><Dt>2026-09-05</Dt></BookgDt><ValDt><Dt>2026-09-05</Dt></ValDt>
    <AcctSvcrRef>BNK-1</AcctSvcrRef>
    <BkTxCd><Domn><Cd>PMNT</Cd><Fmly><Cd>RDDT</Cd><SubFmlyCd>ESDD</SubFmlyCd></Fmly></Domn></BkTxCd>
    <NtryDtls><TxDtls><Refs><EndToEndId>SDD-20260905-000001</EndToEndId></Refs>
      <RltdPties><Dbtr><Nm>Lily POTTER</Nm></Dbtr></RltdPties>
      <RmtInf><Ustrd>PRELEVEMENT SCOLARITE SEPTEMBRE</Ustrd></RmtInf></TxDtls></NtryDtls>
   </Ntry>
   <Ntry>
    <Amt Ccy="EUR">120.00</Amt><CdtDbtInd>CRDT</CdtDbtInd><Sts>BOOK</Sts>
    <BookgDt><Dt>2026-09-12</Dt></BookgDt><ValDt><Dt>2026-09-12</Dt></ValDt>
    <BkTxCd><Domn><Cd>PMNT</Cd><Fmly><Cd>RCDT</Cd><SubFmlyCd>ESCT</SubFmlyCd></Fmly></Domn></BkTxCd>
    <NtryDtls><TxDtls><Refs><EndToEndId>NOTPROVIDED</EndToEndId></Refs>
      <RltdPties><Dbtr><Nm>Harry POTTER</Nm></Dbtr></RltdPties>
      <RmtInf><Ustrd>VIREMENT FACTURE F2026-000123</Ustrd></RmtInf></TxDtls></NtryDtls>
   </Ntry>
   <Ntry>
    <Amt Ccy="EUR">17.50</Amt><CdtDbtInd>DBIT</CdtDbtInd><Sts>BOOK</Sts>
    <BookgDt><Dt>2026-09-30</Dt></BookgDt><ValDt><Dt>2026-09-30</Dt></ValDt>
    <BkTxCd><Domn><Cd>ACMT</Cd><Fmly><Cd>MDOP</Cd><SubFmlyCd>CHRG</SubFmlyCd></Fmly></Domn></BkTxCd>
    <AddtlNtryInf>FRAIS DE TENUE DE COMPTE</AddtlNtryInf>
   </Ntry>
  </Stmt>
 </BkToCstmrStmt>
</Document>"#;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn camt053_reel_anonymise_est_decode() {
        let r = lire(CAMT053_EXEMPLE).unwrap();
        assert_eq!(r.len(), 1);
        let r = &r[0];
        assert_eq!(r.format, FormatReleve::Camt053);
        assert_eq!(r.numero.as_deref(), Some("42"));
        assert_eq!(r.compte_iban.as_deref(), Some("FR1420041010050500013M02606"));
        assert_eq!((r.du.to_string(), r.au.to_string()), ("2026-09-01".into(), "2026-09-30".into()));
        assert_eq!(r.lignes.len(), 3);
        assert_eq!(r.lignes[0].montant_centimes, 8000);
        assert_eq!(r.lignes[0].end_to_end_id.as_deref(), Some("SDD-20260905-000001"));
        assert_eq!(r.lignes[0].contrepartie_nom.as_deref(), Some("Lily POTTER"));
        assert_eq!(r.lignes[1].end_to_end_id, None, "NOTPROVIDED n'est pas un identifiant");
        assert!(r.lignes[1].libelle.contains("F2026-000123"));
        assert_eq!(r.lignes[2].montant_centimes, -1750);
        assert_eq!(r.lignes[2].code_banque.as_deref(), Some("ACMT-MDOP-CHRG"));
        assert_eq!(r.total_credits(), 20_000);
        assert_eq!(r.total_debits(), 1750);
    }

    #[test]
    fn releve_tronque_ou_incoherent_est_refuse_en_entier() {
        let coupe = &CAMT053_EXEMPLE[..CAMT053_EXEMPLE.len() / 2];
        assert!(lire(coupe).is_err());
        // Une écriture manquante : les soldes ne bouclent plus.
        let sans_frais = CAMT053_EXEMPLE.replace("1182.50", "1200.00");
        assert!(matches!(lire(&sans_frais), Err(ErreurReleve::Incoherent(_))));
        let usd = CAMT053_EXEMPLE.replace("<Amt Ccy=\"EUR\">80.00", "<Amt Ccy=\"USD\">80.00");
        assert!(lire(&usd).is_err());
        assert!(lire("<Document><Autre/></Document>").is_err());
    }

    #[test]
    fn camt054_garde_les_avis_et_decode_un_retour() {
        let doc = r#"<Document><BkToCstmrDbtCdtNtfctn><Ntfctn><Id>N1</Id>
          <Ntry><Amt Ccy="EUR">80.00</Amt><CdtDbtInd>DBIT</CdtDbtInd><RvslInd>true</RvslInd><Sts>BOOK</Sts>
          <BookgDt><Dt>2026-10-07</Dt></BookgDt>
          <NtryDtls><TxDtls><Refs><EndToEndId>SDD-1</EndToEndId></Refs>
          <RtrInf><Rsn><Cd>AC04</Cd></Rsn></RtrInf></TxDtls></NtryDtls></Ntry>
        </Ntfctn></BkToCstmrDbtCdtNtfctn></Document>"#;
        let r = lire(doc).unwrap();
        assert_eq!(r[0].format, FormatReleve::Camt054);
        assert!(r[0].lignes[0].retour);
        assert_eq!(r[0].lignes[0].motif_retour.as_deref(), Some("AC04"));
    }

    #[test]
    fn lot_detaille_une_ligne_par_transaction() {
        let doc = r#"<Document><BkToCstmrStmt><Stmt><Id>S</Id>
          <Ntry><Amt Ccy="EUR">100.00</Amt><CdtDbtInd>CRDT</CdtDbtInd><BookgDt><Dt>2026-10-07</Dt></BookgDt>
          <NtryDtls>
            <TxDtls><Refs><EndToEndId>A</EndToEndId></Refs><AmtDtls><TxAmt><Amt Ccy="EUR">60.00</Amt></TxAmt></AmtDtls></TxDtls>
            <TxDtls><Refs><EndToEndId>B</EndToEndId></Refs><AmtDtls><TxAmt><Amt Ccy="EUR">40.00</Amt></TxAmt></AmtDtls></TxDtls>
          </NtryDtls></Ntry></Stmt></BkToCstmrStmt></Document>"#;
        let r = lire(doc).unwrap();
        assert_eq!(r[0].lignes.len(), 2);
        assert_eq!(r[0].lignes[1].montant_centimes, 4000);
        assert_eq!(r[0].lignes[1].end_to_end_id.as_deref(), Some("B"));
    }
}
