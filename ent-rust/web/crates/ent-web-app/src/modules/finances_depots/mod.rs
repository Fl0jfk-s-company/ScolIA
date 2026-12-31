//! Factures aux organismes et suivi de leur dépôt (socle 24, F11) : `/web/comptabilite/organismes`.

use ent_web_api::types_finances::{DepotOrganismeBody, FactureOrganismeDto};
use ent_web_ui::{AccesRefuse, Bouton, EnTetePage, EtatVide, Squelette, Variante};
use leptos::prelude::*;
use leptos_meta::Title;

use crate::modules::finances::modele::euros;
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

pub const ADRESSE_DEPOTS: &str = "/web/comptabilite/organismes";

const CANAUX: [(&str, &str); 4] = [
    ("chorus_pro", "Chorus Pro"),
    ("portail", "Portail de l'organisme"),
    ("courriel", "Courriel"),
    ("courrier", "Courrier"),
];
const ETATS: [(&str, &str); 4] = [
    ("depose", "Déposée"),
    ("accepte", "Acceptée"),
    ("rejete", "Rejetée"),
    ("paye", "Payée"),
];

fn libelle(table: &[(&str, &str)], code: &str) -> String {
    table
        .iter()
        .find(|c| c.0 == code)
        .map_or_else(|| code.to_string(), |c| c.1.to_string())
}

#[component]
pub fn PageDepots() -> impl IntoView {
    let moteur = use_droits_moteur();
    let ctx = session::use_session();
    view! {
        <Title text="Factures aux organismes"/>
        <EnTetePage
            surtitre="Comptabilité".to_string()
            titre="Factures aux organismes".to_string()
            sous_titre="Ce qui est à déposer, rejeté ou payé. Le dépôt se fait sur le site de l'organisme.".to_string()
        />
        {move || match ctx.moi.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ctx.moi.refetch())/> }.into_any(),
            Some(Ok(_)) if !moteur.get().peut_lire_facturation() => view! { <AccesRefuse message="Cette page est réservée à la lecture de la facturation."/> }.into_any(),
            Some(Ok(_)) => view! { <Liste/> }.into_any(),
        }}
        <p><a href="/web/comptabilite">"← Comptabilité"</a></p>
    }
}

#[component]
fn Liste() -> impl IntoView {
    let liste = LocalResource::new(|| async { session::client().factures_organismes().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    view! {
        <RetourEcriture ecriture=ecriture/>
        {move || match liste.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune facture" message="Aucune facture émise à un organisme."/> }.into_any(),
            Some(Ok(l)) => view! {
                <ul class="pile">{l.into_iter().map(|f| view! { <Facture f=f ecriture=ecriture/> }).collect_view()}</ul>
            }.into_any(),
        }}
    }
}

#[component]
fn Facture(f: FactureOrganismeDto, ecriture: Ecriture) -> impl IntoView {
    let id = f.facture_id;
    let canal = RwSignal::new(
        if f.chorus_pro {
            "chorus_pro"
        } else {
            "courriel"
        }
        .to_string(),
    );
    let etat = RwSignal::new("depose".to_string());
    let reference = RwSignal::new(f.reference.clone().unwrap_or_default());
    let dernier = match (&f.statut, &f.canal, f.le) {
        (Some(s), Some(c), Some(le)) => format!(
            "{} le {} ({})",
            libelle(&ETATS, s),
            le.format("%d/%m/%Y"),
            libelle(&CANAUX, c)
        ),
        _ => "À déposer".to_string(),
    };
    let champ = move |nom: &str| format!("dep-{nom}-{}", id.simple());
    view! {
        <li class="carte">
            <p><strong>{format!("{} : {}", f.numero, f.organisme)}</strong>", "{euros(f.total_centimes)}</p>
            <p>{dernier}</p>
            <form class="pile" novalidate=true on:submit=move |ev| {
                ev.prevent_default();
                let b = DepotOrganismeBody {
                    canal: canal.get_untracked(),
                    statut: etat.get_untracked(),
                    le: chrono::Utc::now().date_naive(),
                    reference: Some(reference.get_untracked()),
                    note: None,
                };
                ecriture.lancer(async move {
                    session::client().noter_depot_organisme(id, &b).await?;
                    Ok("Étape notée.".to_string())
                });
            }>
                <label class="ui-champ__libelle" for=champ("canal")>"Canal"</label>
                <select id=champ("canal") class="ui-champ__controle" on:change=move |e| canal.set(event_target_value(&e))>
                    {CANAUX.iter().map(|c| view! { <option value=c.0 selected=move || canal.get() == c.0>{c.1}</option> }).collect_view()}
                </select>
                <label class="ui-champ__libelle" for=champ("etat")>"Nouvel état"</label>
                <select id=champ("etat") class="ui-champ__controle" on:change=move |e| etat.set(event_target_value(&e))>
                    {ETATS.iter().map(|c| view! { <option value=c.0>{c.1}</option> }).collect_view()}
                </select>
                <label class="ui-champ__libelle" for=champ("ref")>"Référence du dépôt"</label>
                <input id=champ("ref") class="ui-champ__controle" type="text" maxlength="80" prop:value=move || reference.get()
                    on:input=move |e| reference.set(event_target_value(&e))/>
                <Bouton variante=Variante::Secondaire soumettre=true en_cours=ecriture.en_cours>"Noter"</Bouton>
            </form>
        </li>
    }
}
