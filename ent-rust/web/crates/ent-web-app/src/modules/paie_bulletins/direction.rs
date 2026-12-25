//! Page `/web/paie/bulletins` : la direction consulte **un** bulletin individuel (RHP-193). Salarié, mois, **motif obligatoire** ;
//! chaque consultation est journalisée et visible du salarié. Jamais en masse : le serveur plafonne les consultations par heure.

use ent_types::paie_rh16::{BulletinConsulteDto, BulletinReferenceDto};
use ent_web_api::ApiError;
use ent_web_ui::{
    AccesRefuse, Bouton, ChampTexte, EnTetePage, EtatVide, Selection, Squelette, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use super::mes_bulletins::TableLignes;
use super::modele::{euros, motif_valide, phrase_mois};
use crate::modules::paie_variables::modele::libelle_salarie;
use crate::noyau::coquille::{use_droits, use_droits_moteur};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

#[component]
pub fn PageBulletinsDirection() -> impl IntoView {
    let droits = use_droits();
    let moteur = use_droits_moteur();
    view! {
        <Title text="Consulter un bulletin"/>
        <EnTetePage
            surtitre="Paie".to_string()
            titre="Consulter un bulletin".to_string()
            sous_titre="Un bulletin à la fois, avec un motif : le salarié voit la consultation.".to_string()
        />
        {move || if droits.get().personnel && moteur.get().peut_lire_calculs_paie() {
            view! { <Contenu/> }.into_any()
        } else {
            view! { <AccesRefuse message="Cette page est réservée à qui lit les bulletins individuels."/> }.into_any()
        }}
    }
}

fn invalide(m: &str) -> ApiError {
    ApiError::Invalide(m.into())
}

#[component]
fn Contenu() -> impl IntoView {
    let ecriture = Ecriture::nouveau(Callback::new(|_| {}));
    let salaries = LocalResource::new(|| async { session::client().rh_salaries().await });
    let salarie = RwSignal::new(String::new());
    let bulletin = RwSignal::new(String::new());
    let motif = RwSignal::new(String::new());
    let resultat = RwSignal::new(None::<BulletinConsulteDto>);
    let bulletins = LocalResource::new(move || {
        let s = salarie.get();
        async move {
            match s.parse::<Uuid>() {
                Ok(id) => session::client().paie_bulletins_du_salarie(id).await,
                Err(_) => Ok(Vec::new()),
            }
        }
    });
    // Changer de salarié ou de bulletin efface le bulletin affiché : rien ne reste à l'écran sans motif.
    // Un changement de salarié vide aussi le bulletin et le motif : l'ancien choix ne part jamais sous un autre nom.
    Effect::new(move |_| {
        let _ = salarie.get();
        bulletin.set(String::new());
        motif.set(String::new());
    });
    Effect::new(move |_| {
        let _ = (salarie.get(), bulletin.get());
        resultat.set(None);
    });
    let consulter = Callback::new(move |_| {
        let (b, m) = (bulletin.get_untracked(), motif.get_untracked());
        ecriture.lancer(async move {
            let id: Uuid = b.parse().map_err(|_| invalide("Choisissez un bulletin."))?;
            let m = motif_valide(&m).map_err(invalide)?;
            let d = session::client().paie_consulter_bulletin(id, &m).await?;
            resultat.set(Some(d));
            Ok("Bulletin consulté. La consultation est notée au dossier du salarié.".to_string())
        });
    });
    view! {
        <RetourEcriture ecriture=ecriture/>
        <section class="rh-section" aria-labelledby="bd-choix">
            <h2 id="bd-choix" class="vs-section-titre">"Salarié et mois"</h2>
            {move || match salaries.get() {
                None => view! { <Squelette lignes=1 libelle="Chargement des salariés…"/> }.into_any(),
                Some(Err(ApiError::Interdit(_))) => view! {
                    <EtatVide titre="Liste des salariés indisponible" message="Choisir un salarié demande aussi le droit de lire les dossiers des ressources humaines."/>
                }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| salaries.refetch())/> }.into_any(),
                Some(Ok(l)) => {
                    let mut options = vec![(String::new(), "Choisir un salarié…".to_string())];
                    options.extend(l.iter().map(|s| (s.id.to_string(), libelle_salarie(s))));
                    view! { <Selection id="bd-s" libelle="Salarié concerné" valeur=salarie options=options requis=true/> }.into_any()
                }
            }}
            {move || match bulletins.get() {
                None => view! { <Squelette lignes=1 libelle="Chargement des bulletins…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| bulletins.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun bulletin" message="Aucun bulletin validé pour ce salarié (ou choisissez un salarié)."/> }.into_any(),
                Some(Ok(l)) => {
                    let mut options = vec![(String::new(), "Choisir un bulletin…".to_string())];
                    options.extend(l.iter().map(libelle_option));
                    view! { <Selection id="bd-b" libelle="Bulletin" valeur=bulletin options=options requis=true/> }.into_any()
                }
            }}
        </section>
        <section class="rh-section" aria-labelledby="bd-motif">
            <h2 id="bd-motif" class="vs-section-titre">"Motif de la consultation"</h2>
            <ChampTexte
                id="bd-motif-champ"
                libelle="Motif (obligatoire, 10 à 500 caractères)"
                valeur=motif
                requis=true
                aide="Le motif est conservé et affiché au salarié."
            />
            <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=consulter>"Consulter le bulletin"</Bouton>
        </section>
        {move || resultat.get().map(|b| view! {
            <section class="rh-section" aria-labelledby="bd-resultat" aria-live="polite">
                <h2 id="bd-resultat" class="vs-section-titre">"Bulletin consulté"</h2>
                <VueConsultee bulletin=b/>
            </section>
        })}
    }
}

/// Ce que la direction voit : aucun impôt, aucun net à payer (R-RH58).
#[component]
fn VueConsultee(bulletin: BulletinConsulteDto) -> impl IntoView {
    let titre = format!(
        "Bulletin de {} (n° {})",
        phrase_mois(bulletin.resume.annee, bulletin.resume.mois),
        bulletin.resume.numero
    );
    let totaux = format!(
        "Brut : {} · Cotisations salariales : {} · Net social : {}",
        euros(bulletin.brut_centimes),
        euros(bulletin.total_cotisations_sal_centimes),
        euros(bulletin.net_social_centimes)
    );
    view! {
        <h3 class="vs-section-titre">{titre}</h3>
        <p>{totaux}</p>
        <p class="texte-attenue">"L'impôt à la source et le net versé ne sont visibles que du salarié et de la gestionnaire de paie."</p>
        <TableLignes lignes=bulletin.lignes/>
    }
}

fn libelle_option(b: &BulletinReferenceDto) -> (String, String) {
    (
        b.id.to_string(),
        format!("{} (n° {})", phrase_mois(b.annee, b.mois), b.numero),
    )
}
