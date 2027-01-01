//! La fiche d'un rendez-vous, pour son hôte (socle 19, lot AG4) : ce qui s'est passé, les rendez-vous précédents, la
//! suite notée et l'ajout d'un collègue. La suite est interne : les familles ne la voient jamais (le serveur s'en
//! assure).

use ent_types::agenda::FicheRdv;
use ent_web_ui::{Bouton, Selection, Squelette, Taille, Variante, ZoneTexte};
use leptos::prelude::*;
use uuid::Uuid;

use super::rdv::{horaire_rdv, libelle_statut_rdv};
use crate::noyau::ecriture::Ecriture;
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::date_heure_paris;

#[component]
pub fn FicheDeLHote(id: Uuid, ecriture: Ecriture) -> impl IntoView {
    let ouverte = RwSignal::new(false);
    view! {
        <p>
            <Bouton variante=Variante::Discret taille=Taille::Compacte on_click=Callback::new(move |_| ouverte.update(|o| *o = !*o))>
                {move || if ouverte.get() { "Fermer la fiche" } else { "Ouvrir la fiche" }}
            </Bouton>
        </p>
        {move || ouverte.get().then(|| view! { <Fiche id=id ecriture=ecriture/> })}
    }
}

#[component]
fn Fiche(id: Uuid, ecriture: Ecriture) -> impl IntoView {
    let fiche =
        LocalResource::new(move || async move { session::client().agenda_rdv_fiche(id).await });
    view! {
        {move || match fiche.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement de la fiche…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| fiche.refetch())/> }.into_any(),
            Some(Ok(f)) => view! { <Contenu id=id f=f ecriture=ecriture/> }.into_any(),
        }}
    }
}

#[component]
fn Contenu(id: Uuid, f: FicheRdv, ecriture: Ecriture) -> impl IntoView {
    let clos = matches!(f.rdv.statut.as_str(), "annule" | "refuse");
    let note_possible = matches!(f.rdv.statut.as_str(), "confirme" | "honore" | "non_venu");
    let ajout_possible = matches!(
        f.rdv.statut.as_str(),
        "demande" | "propose" | "confirme" | "a_revoir"
    );
    let suite = RwSignal::new(String::new());
    view! {
        <section class="agd-fiche" aria-label="Fiche du rendez-vous">
            <h3>"Ce qui s'est passé"</h3>
            <ul class="jvs-liste">
                {f.faits.into_iter().map(|x| view! {
                    <li class="jvs-ligne">
                        {format!("{} : {}", date_heure_paris(x.le), x.fait)}
                        {x.par_nom.map(|n| format!(" ({n})"))}
                        {x.motif_public.map(|m| format!(", motif : {m}"))}
                    </li>
                }).collect_view()}
            </ul>
            {(!f.precedents.is_empty()).then(|| view! {
                <h3>"Rendez-vous précédents"</h3>
                <ul class="jvs-liste">
                    {f.precedents.iter().map(|p| view! {
                        <li class="jvs-ligne">{format!("{} · {}", horaire_rdv(p), libelle_statut_rdv(&p.statut))}</li>
                    }).collect_view()}
                </ul>
            })}
            {(!f.suites.is_empty()).then(|| view! {
                <h3>"Suite notée (visible des seuls personnels concernés)"</h3>
                <ul class="jvs-liste">
                    {f.suites.into_iter().map(|t| view! { <li class="jvs-ligne">{t}</li> }).collect_view()}
                </ul>
            })}
            {note_possible.then(|| view! {
                <ZoneTexte id=format!("rdv-{id}-suite") libelle="Noter la suite (400 caractères au plus)" valeur=suite/>
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours
                    desactive=Signal::derive(move || suite.with(|s| s.trim().is_empty() || s.trim().chars().count() > 400))
                    on_click=Callback::new(move |_| {
                        let t = suite.get_untracked().trim().to_string();
                        ecriture.lancer(async move {
                            session::client().agenda_rdv_suite(id, &t).await?;
                            Ok("Suite enregistrée.".to_string())
                        });
                    })>
                    "Enregistrer la suite"
                </Bouton>
            })}
            {(ajout_possible && !clos).then(|| view! { <Ajouter id=id ecriture=ecriture/> })}
        </section>
    }
}

/// Ajouter un collègue au rendez-vous.
#[component]
fn Ajouter(id: Uuid, ecriture: Ecriture) -> impl IntoView {
    let choisi = RwSignal::new(String::new());
    let collegues =
        LocalResource::new(|| async { session::client().agenda_contexte_lieux().await });
    view! {
        {move || collegues.get().and_then(Result::ok).filter(|c| !c.collegues.is_empty()).map(|c| {
            let mut options = vec![(String::new(), "Choisir un collègue".to_string())];
            options.extend(c.collegues.into_iter().map(|p| (p.user_id.to_string(), p.nom)));
            view! {
                <Selection id=format!("rdv-{id}-ajout") libelle="Associer un collègue" valeur=choisi options=options/>
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours
                    desactive=Signal::derive(move || Uuid::parse_str(&choisi.get()).is_err())
                    on_click=Callback::new(move |_| {
                        let Ok(u) = Uuid::parse_str(&choisi.get_untracked()) else {
                            ecriture.manque("Choisissez une personne.");
                            return;
                        };
                        ecriture.lancer(async move {
                            session::client().agenda_rdv_participant(id, u).await?;
                            Ok("Collègue associé au rendez-vous.".to_string())
                        });
                    })>
                    "Associer"
                </Bouton>
            }
        })}
    }
}
