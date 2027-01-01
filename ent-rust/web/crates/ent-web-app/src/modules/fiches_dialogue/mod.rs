//! Fiches de dialogue d'orientation (socle 23) : `/web/fiches-dialogue`.
//! La famille et l'élève remplissent et signent ; le professeur principal prépare l'avis du conseil ;
//! l'établissement règle les campagnes, décide et conduit les appels. Le serveur juge tous les droits.

mod commission;
mod fiche;
mod gestion;
mod lien;
pub mod modele;
mod piece;

use ent_web_ui::{
    AccesRefuse, Badge, Bouton, EnTetePage, EtatVide, OptionSegment, Segmente, Squelette, TonEtat,
    Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::noyau::coquille::{use_droits, use_droits_moteur};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

pub use commission::PageCommissionAppel;
pub use lien::PageFicheLien;

pub const ADRESSE_FICHES_DIALOGUE: &str = "/web/fiches-dialogue";

#[component]
pub fn PageFichesDialogue() -> impl IntoView {
    let droits = use_droits();
    let ctx = session::use_session();
    view! {
        <Title text="Fiches de dialogue"/>
        <EnTetePage
            surtitre="Orientation".to_string()
            titre="Fiches de dialogue".to_string()
            sous_titre="Vœux d'orientation, avis du conseil de classe, décision et appel.".to_string()
        />
        {move || match ctx.moi.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ctx.moi.refetch())/> }.into_any(),
            Some(Ok(_)) => {
                let d = droits.get();
                if d.personnel {
                    view! { <Personnel/> }.into_any()
                } else if d.portail_famille || d.mes_absences {
                    view! { <MesFiches personnel=false/> }.into_any()
                } else {
                    view! { <AccesRefuse message="Cette page ne vous concerne pas."/> }.into_any()
                }
            }
        }}
    }
}

#[component]
fn Personnel() -> impl IntoView {
    let moteur = use_droits_moteur();
    let gere = Memo::new(move |_| {
        let m = moteur.get();
        m.a_etablissement("orientation.campagnes_gerer") || m.a_etablissement("orientation.suivre")
    });
    let section = RwSignal::new("campagnes".to_string());
    view! {
        {move || if gere.get() {
            let onglets = vec![
                OptionSegment::new("campagnes", "Campagnes"),
                OptionSegment::new("eleves", "Mes élèves (professeur principal)"),
            ];
            view! {
                <Segmente nom="fdo-section" legende="Vue" options=onglets valeur=section/>
                {move || if section.get() == "eleves" {
                    view! { <MesFiches personnel=true/> }.into_any()
                } else {
                    view! { <gestion::Campagnes/> }.into_any()
                }}
            }.into_any()
        } else {
            view! { <MesFiches personnel=true/> }.into_any()
        }}
    }
}

/// Liste des fiches de la famille, de l'élève ou du professeur principal ; une fiche s'ouvre à la place.
#[component]
fn MesFiches(personnel: bool) -> impl IntoView {
    let liste = LocalResource::new(|| async { session::client().fdo_mes_fiches().await });
    let ouverte = RwSignal::new(None::<Uuid>);
    view! {
        {move || match ouverte.get() {
            Some(id) => view! { <fiche::Fiche id=id on_retour=Callback::new(move |_| { ouverte.set(None); liste.refetch(); })/> }.into_any(),
            None => match liste.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => {
                    let message = if personnel {
                        "Aucune fiche ouverte pour vos élèves."
                    } else {
                        "Aucune fiche de dialogue ne vous est adressée pour le moment."
                    };
                    view! { <EtatVide titre="Aucune fiche" message=message/> }.into_any()
                }
                Some(Ok(l)) => view! {
                    <ul class="fgc-liste">
                        {l.into_iter().map(|f| {
                            let id = f.id;
                            view! {
                                <li>
                                    <strong>{f.eleve_prenom}</strong> " · " {f.campagne} " "
                                    <Badge libelle=modele::libelle_statut(&f.statut) ton=TonEtat::Neutre/>
                                    {f.a_faire.then(|| view! { " " <Badge libelle="À faire" ton=TonEtat::Avertissement/> })}
                                    <p>{f.prochaine_action}</p>
                                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouverte.set(Some(id)))>"Ouvrir la fiche"</Bouton>
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any(),
            },
        }}
    }
}
