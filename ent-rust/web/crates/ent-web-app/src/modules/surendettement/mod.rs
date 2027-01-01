//! Surendettement (socle 25, lot P13) : `/web/surendettement`, comptabilité et direction. Déclarer une procédure à la date de
//! recevabilité (l'état de créance est figé), poser la date du BODACC, enregistrer la décision de la commission. Le serveur
//! exclut du prélèvement les échéances antérieures à la recevabilité ; rien n'est décidé sans une personne habilitée.

use ent_types::paiements_surendettement::{EcheancierCommissionBody, SurendettementDto};
use ent_web_api::ApiError;
use ent_web_ui::{
    AccesRefuse, Alerte, Bouton, ChampTexte, EnTetePage, EtatVide, Niveau, Selection, Squelette,
    Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::modules::finances_comptes::SelectionFoyer;
use crate::modules::pilotage_paiements::euros;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

pub const ADRESSE_SURENDETTEMENT: &str = "/web/surendettement";

pub fn libelle_statut(s: &str) -> &'static str {
    match s {
        "ouvert" => "Recevable, en attente de décision",
        "plan" => "Plan conventionnel de redressement",
        "mesures" => "Mesures imposées",
        "efface" => "Dette effacée",
        "retabli" => "Rétablissement personnel",
        _ => "Statut inconnu",
    }
}

/// `AAAA-MM-JJ` valide.
pub fn jour_valide(s: &str) -> bool {
    chrono::NaiveDate::parse_from_str(s.trim(), "%Y-%m-%d").is_ok()
}

/// Montant en euros saisi (`12,50` ou `12.50`) → centimes, strictement positif.
pub fn centimes_saisis(s: &str) -> Option<i64> {
    let t = s.trim().replace(',', ".");
    let (e, c) = t.split_once('.').unwrap_or((&t, ""));
    if e.is_empty()
        || !e.bytes().all(|b| b.is_ascii_digit())
        || c.len() > 2
        || !c.bytes().all(|b| b.is_ascii_digit())
    {
        return None;
    }
    let cents = format!("{c:0<2}").parse::<i64>().ok()?;
    let total = e
        .parse::<i64>()
        .ok()?
        .checked_mul(100)?
        .checked_add(cents)?;
    (total > 0).then_some(total)
}

/// Saisie de l'échéancier de la commission.
pub fn saisie_echeancier(
    nb: &str,
    premiere: &str,
    total: &str,
) -> Result<EcheancierCommissionBody, &'static str> {
    let nb_echeances = nb
        .trim()
        .parse::<i32>()
        .ok()
        .filter(|n| (1..=84).contains(n))
        .ok_or("Indiquez le nombre de mensualités (1 à 84).")?;
    let premiere_echeance = chrono::NaiveDate::parse_from_str(premiere.trim(), "%Y-%m-%d")
        .map_err(|_| "Indiquez la première mensualité (AAAA-MM-JJ).")?;
    let montant_centimes = if total.trim().is_empty() {
        None
    } else {
        Some(centimes_saisis(total).ok_or("Total à rembourser illisible (ex. 1200,50).")?)
    };
    Ok(EcheancierCommissionBody {
        nb_echeances,
        premiere_echeance,
        montant_centimes,
    })
}

#[component]
pub fn PageSurendettement() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let liste = LocalResource::new(move || {
        version.get();
        async { session::client().surendettements(false).await }
    });
    view! {
        <Title text="Surendettement"/>
        <EnTetePage titre="Procédures de surendettement"
            sous_titre="Dès la recevabilité, les créances antérieures ne sont plus prélevées ni relancées".to_string()/>
        <RetourEcriture ecriture=ecriture/>
        {move || match liste.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement des procédures…"/> }.into_any(),
            Some(Err(ApiError::Interdit(_))) => view! { <AccesRefuse message="Cet espace est réservé à la comptabilité et à la direction."/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(l)) => view! {
                <FormulaireDeclaration ecriture=ecriture/>
                {if l.is_empty() {
                    view! { <EtatVide titre="Aucune procédure" message="Aucune procédure de surendettement n'est déclarée."/> }.into_any()
                } else {
                    l.into_iter().map(|p| view! { <CarteProcedure p=p ecriture=ecriture/> }).collect_view().into_any()
                }}
            }.into_any(),
        }}
    }
}

#[component]
fn FormulaireDeclaration(ecriture: Ecriture) -> impl IntoView {
    let foyer = RwSignal::new(String::new());
    let commission = RwSignal::new(String::new());
    let recevabilite = RwSignal::new(String::new());
    let bodacc = RwSignal::new(String::new());
    let invalide = RwSignal::new(None::<String>);
    let declarer = move || {
        let Ok(f) = Uuid::parse_str(foyer.get_untracked().trim()) else {
            invalide.set(Some("Choisissez le foyer.".into()));
            return;
        };
        let c = commission.get_untracked();
        if c.trim().is_empty() {
            invalide.set(Some("Indiquez la commission de surendettement.".into()));
            return;
        }
        let r = recevabilite.get_untracked();
        if !jour_valide(&r) {
            invalide.set(Some(
                "Indiquez la date de recevabilité (AAAA-MM-JJ).".into(),
            ));
            return;
        }
        let b = bodacc.get_untracked();
        if !b.trim().is_empty() && !jour_valide(&b) {
            invalide.set(Some(
                "La date du BODACC doit être au format AAAA-MM-JJ.".into(),
            ));
            return;
        }
        invalide.set(None);
        ecriture.lancer(async move {
            let b = (!b.trim().is_empty()).then(|| b.trim().to_string());
            let p = session::client()
                .surendettement_declarer(f, c.trim(), r.trim(), b.as_deref())
                .await?;
            Ok(format!(
                "Procédure n° {} déclarée : créance figée à {}.",
                p.numero,
                euros(p.creance_centimes)
            ))
        });
    };
    view! {
        <section class="pile carte" aria-labelledby="sur-decl">
            <h2 id="sur-decl" class="vs-section-titre">"Déclarer une procédure"</h2>
            <p>"La déclaration fige l'état de créance du foyer à la date de recevabilité et suspend ses relances."</p>
            <SelectionFoyer id="sur-foyer" valeur=foyer/>
            <ChampTexte id="sur-commission".to_string() libelle="Commission".to_string() valeur=commission requis=true/>
            <ChampTexte id="sur-recev".to_string() libelle="Date de recevabilité (AAAA-MM-JJ)".to_string() valeur=recevabilite requis=true/>
            <ChampTexte id="sur-bodacc".to_string() libelle="Publication au BODACC (AAAA-MM-JJ, facultatif)".to_string() valeur=bodacc requis=false/>
            {move || invalide.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            <Bouton variante=Variante::Primaire desactive=Signal::derive(move || ecriture.en_cours.get())
                on_click=Callback::new(move |_| declarer())>"Déclarer la procédure"</Bouton>
        </section>
    }
}

#[component]
fn CarteProcedure(p: SurendettementDto, ecriture: Ecriture) -> impl IntoView {
    let id = p.id;
    let en_cours = matches!(p.statut.as_str(), "ouvert" | "plan" | "mesures");
    let decision = RwSignal::new("plan".to_string());
    let motif = RwSignal::new(String::new());
    let perte = RwSignal::new(String::new());
    let date_bodacc = RwSignal::new(String::new());
    let nb = RwSignal::new(String::new());
    let premiere = RwSignal::new(String::new());
    let total = RwSignal::new(String::new());
    let invalide = RwSignal::new(None::<String>);
    let sans_bodacc = p.date_bodacc.is_none();
    let poser_bodacc = move || {
        let d = date_bodacc.get_untracked();
        if !jour_valide(&d) {
            invalide.set(Some(
                "La date du BODACC doit être au format AAAA-MM-JJ.".into(),
            ));
            return;
        }
        invalide.set(None);
        ecriture.lancer(async move {
            session::client()
                .surendettement_bodacc(id, d.trim())
                .await?;
            Ok("Date du BODACC enregistrée.".to_string())
        });
    };
    let decider = move || {
        let m = motif.get_untracked();
        if m.trim().is_empty() {
            invalide.set(Some(
                "Indiquez le motif ou la référence de la décision.".into(),
            ));
            return;
        }
        let d = decision.get_untracked();
        let perte_centimes = if d == "efface" {
            let Some(c) = centimes_saisis(&perte.get_untracked()) else {
                invalide.set(Some(
                    "Indiquez le montant perdu en euros (ex. 120,50).".into(),
                ));
                return;
            };
            Some(c)
        } else {
            None
        };
        let echeancier = if matches!(d.as_str(), "plan" | "mesures")
            && (d == "plan" || !nb.get_untracked().trim().is_empty())
        {
            match saisie_echeancier(
                &nb.get_untracked(),
                &premiere.get_untracked(),
                &total.get_untracked(),
            ) {
                Ok(e) => Some(e),
                Err(m) => {
                    invalide.set(Some(m.into()));
                    return;
                }
            }
        } else {
            None
        };
        invalide.set(None);
        ecriture.lancer(async move {
            session::client()
                .surendettement_decider(id, &d, m.trim(), perte_centimes, echeancier)
                .await?;
            Ok("Décision enregistrée.".to_string())
        });
    };
    view! {
        <section class="pile carte" role="group" aria-label=format!("Procédure {}", p.numero)>
            <p><strong>{format!("Procédure n° {} — {}", p.numero, p.foyer)}</strong>{format!(" — {}", libelle_statut(&p.statut))}</p>
            <p>{format!("Commission : {}. Recevabilité : {}. Créance figée : {} ({} pièce(s)).",
                p.commission, p.date_recevabilite.format("%d/%m/%Y"), euros(p.creance_centimes), p.nb_pieces)}</p>
            {p.date_bodacc.map(|d| view! { <p>{format!("Publication au BODACC : {}.", d.format("%d/%m/%Y"))}</p> })}
            {p.limite_declaration_creance.map(|d| view! { <p class="texte-attenue">{format!("Déclaration de la créance avant le {}.", d.format("%d/%m/%Y"))}</p> })}
            {p.limite_bodacc.map(|d| view! { <p class="texte-attenue">{format!("Limite après publication au BODACC : {}.", d.format("%d/%m/%Y"))}</p> })}
            {p.perte_centimes.map(|c| view! { <p>{format!("Perte constatée : {}.", euros(c))}</p> })}
            {p.plan_numero.map(|n| view! { <p>{format!("Échéancier de la commission : plan n° {n}, suivi dans les plans de paiement.")}</p> })}
            {p.decision_motif.clone().map(|m| view! { <p>{format!("Décision : {m}")}</p> })}
            {en_cours.then(|| view! {
                <div class="pile">
                    {sans_bodacc.then(|| view! {
                        <ChampTexte id=format!("sur-bod-{id}") libelle="Date de publication au BODACC (AAAA-MM-JJ)".to_string() valeur=date_bodacc requis=false/>
                        <Bouton variante=Variante::Secondaire desactive=Signal::derive(move || ecriture.en_cours.get())
                            on_click=Callback::new(move |_| poser_bodacc())>"Enregistrer la date"</Bouton>
                    })}
                    <Selection id=format!("sur-dec-{id}") libelle="Décision de la commission".to_string() valeur=decision options=vec![
                        ("plan".to_string(), "Plan conventionnel".to_string()),
                        ("mesures".to_string(), "Mesures imposées".to_string()),
                        ("efface".to_string(), "Effacement de la dette".to_string()),
                        ("retabli".to_string(), "Rétablissement personnel".to_string()),
                    ]/>
                    <ChampTexte id=format!("sur-mot-{id}") libelle="Motif ou référence de la décision".to_string() valeur=motif requis=true/>
                    <ChampTexte id=format!("sur-per-{id}") libelle="Montant perdu en euros (effacement seulement)".to_string() valeur=perte requis=false/>
                    <p class="texte-attenue">"Échéancier fixé par la commission (obligatoire pour un plan) : la famille le verra dans ses plans de paiement."</p>
                    <ChampTexte id=format!("sur-nb-{id}") libelle="Nombre de mensualités (1 à 84)".to_string() valeur=nb requis=false/>
                    <ChampTexte id=format!("sur-prem-{id}") libelle="Première mensualité (AAAA-MM-JJ)".to_string() valeur=premiere requis=false/>
                    <ChampTexte id=format!("sur-tot-{id}") libelle="Total à rembourser en euros (vide : toute la créance restante)".to_string() valeur=total requis=false/>
                    {move || invalide.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
                    <Bouton variante=Variante::Primaire desactive=Signal::derive(move || ecriture.en_cours.get())
                        on_click=Callback::new(move |_| decider())>"Enregistrer la décision"</Bouton>
                </div>
            })}
        </section>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saisies() {
        assert_eq!(centimes_saisis("12,5"), Some(1250));
        assert_eq!(centimes_saisis("120.50"), Some(12050));
        assert_eq!(centimes_saisis("0"), None);
        assert_eq!(centimes_saisis("1,234"), None);
        assert_eq!(centimes_saisis("abc"), None);
        assert!(jour_valide("2026-12-18"));
        assert!(!jour_valide("18/12/2026"));
        assert_eq!(libelle_statut("efface"), "Dette effacée");
        assert_eq!(
            saisie_echeancier("12", "2027-02-05", "")
                .unwrap()
                .montant_centimes,
            None
        );
        assert!(saisie_echeancier("0", "2027-02-05", "").is_err());
    }
}
