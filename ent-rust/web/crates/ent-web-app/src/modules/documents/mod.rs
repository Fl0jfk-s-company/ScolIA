//! « Documents » : les espaces de travail des personnels (`/web/documents`) et leur contenu (`/web/documents/{id}`) :
//! parcourir, envoyer, télécharger, partager, renommer, déplacer, corbeille, versions, membres. Le serveur reste seul juge
//! des droits : un espace hors de portée répond « introuvable », et l'écran ne montre que les actions que le rôle permet.

mod administration;
mod casier;
mod cours;
mod echanges;
mod espace;
mod fichiers;
mod joindre;
pub mod modele;
mod portfolio;

pub use casier::CasierRecu;
pub use espace::PageEspace;
pub use joindre::{joindre_choisis, ChoisirDocuments};
pub use portfolio::PortfolioEleve;

use ent_web_api::{EspaceResume, PartageRecu};
use ent_web_ui::{
    Badge, Bouton, ChampTexte, Dialogue, EnTetePage, EtatVide, Squelette, TonEtat, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use leptos_router::components::A;
use leptos_router::hooks::use_navigate;

use self::administration::AdministrationEspaces;
use self::casier::MesRemises;
use self::cours::NouveauxEspaces;
use self::echanges::{MotsAlerte, RechercheDocuments, Signalements};
use self::espace::BoutonTelecharger;
use self::modele::{libelle_droit, libelle_role, taille_lisible};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::date_heure_paris;

pub const ADRESSE: &str = "/web/documents";

#[component]
pub fn PageDocuments() -> impl IntoView {
    let espaces = LocalResource::new(|| async {
        // « Mon espace » est créé à la première visite : chacun a toujours un endroit où déposer.
        session::client().espaces_ouvrir_mon_espace().await?;
        session::client().espaces().await
    });
    let partages =
        LocalResource::new(|| async { session::client().espaces_partages_avec_moi().await });
    let nouveau = RwSignal::new(false);
    let libelle = RwSignal::new(String::new());
    let ecriture = Ecriture::nouveau(Callback::new(move |_| espaces.refetch()));
    let aller = use_navigate();
    let autres = RwSignal::new(false);
    let ouvrir_espace = {
        let aller = aller.clone();
        Callback::new(move |id: uuid::Uuid| aller(&format!("{ADRESSE}/{id}"), Default::default()))
    };

    let creer = Callback::new(move |_| {
        let nom = libelle.get_untracked().trim().to_string();
        if nom.is_empty() {
            return;
        }
        nouveau.set(false);
        let aller = aller.clone();
        ecriture.lancer(async move {
            let e = session::client().espaces_creer(&nom).await?;
            aller(&format!("{ADRESSE}/{}", e.id), Default::default());
            Ok("Espace créé.".to_string())
        });
    });

    view! {
        <Title text="Documents"/>
        <EnTetePage
            surtitre="Travail".to_string()
            titre="Documents".to_string()
            sous_titre="Votre espace personnel, les espaces partagés entre collègues et ce qu'on vous a confié.".to_string()
        />
        <RetourEcriture ecriture=ecriture/>
        <RechercheDocuments/>
        <Signalements/>
        <div class="documents__outils">
            <Bouton variante=Variante::Primaire on_click=Callback::new(move |_| { libelle.set(String::new()); nouveau.set(true); })>
                "Nouvel espace partagé"
            </Bouton>
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| autres.set(true))>
                "Projet, classe, service"
            </Bouton>
        </div>
        <h2>"Espaces"</h2>
        {move || match espaces.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement des espaces…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| espaces.refetch())/> }.into_any(),
            Some(Ok(l)) => view! { <ListeEspaces espaces=l/> }.into_any(),
        }}
        <MesRemises/>
        <ReglageBureautique/>
        <MotsAlerte/>
        <AdministrationEspaces/>
        <h2>"Partagés avec moi"</h2>
        {move || match partages.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement des partages…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| partages.refetch())/> }.into_any(),
            Some(Ok(l)) => {
                if l.iter().any(|p| !p.vu) {
                    leptos::task::spawn_local(async { let _ = session::client().espaces_marquer_vu().await; });
                }
                view! { <ListePartages partages=l/> }.into_any()
            }
        }}
        <Dialogue ouvert=autres titre="Projet, classe, service ou instance" id="doc-autres">
            <Show when=move || autres.get()>
                <NouveauxEspaces aller=ouvrir_espace/>
            </Show>
            <div class="ui-dialogue__actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| autres.set(false))>"Fermer"</Bouton>
            </div>
        </Dialogue>
        <Dialogue ouvert=nouveau titre="Nouvel espace partagé" id="doc-nouvel-espace">
            <ChampTexte id="doc-espace-nom" libelle="Nom de l'espace" valeur=libelle requis=true/>
            <p>"Vous pourrez ensuite inviter des collègues depuis l'espace."</p>
            <div class="ui-dialogue__actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| nouveau.set(false))>"Annuler"</Bouton>
                <Bouton variante=Variante::Primaire on_click=creer>"Créer"</Bouton>
            </div>
        </Dialogue>
    }
}

/// Réglage de l'établissement, pour la direction : la conversion est éteinte tant qu'on ne l'active pas.
#[component]
fn ReglageBureautique() -> impl IntoView {
    let reglage = LocalResource::new(|| async { session::client().bureautique_reglage().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| reglage.refetch()));
    view! {
        {move || reglage.get().and_then(Result::ok).filter(|r| r.peut_regler).map(|r| {
            let active = r.conversion == "simulee";
            view! {
                <h2>"Conversion de documents"</h2>
                <RetourEcriture ecriture=ecriture/>
                <p>{if active {
                    "Mode simulé : le bouton « Aperçu converti » apparaît, mais aucun document n'est converti ni envoyé."
                } else {
                    "Éteinte. Le moteur de conversion n'est pas encore installé."
                }}</p>
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ecriture.lancer(async move {
                    session::client().bureautique_regler(!active).await?;
                    Ok(if active { "Conversion éteinte.".to_string() } else { "Mode simulé activé.".to_string() })
                }))>{if active { "Éteindre" } else { "Activer le mode simulé" }}</Bouton>
            }
        })}
    }
}

#[component]
fn ListeEspaces(espaces: Vec<EspaceResume>) -> impl IntoView {
    view! {
        <ul class="documents__espaces">
            {espaces.into_iter().map(|e| view! {
                <li class="documents__carte">
                    <A href=format!("{ADRESSE}/{}", e.id)><strong>{e.libelle.clone()}</strong></A>
                    {e.invitation_non_vue.then(|| view! { <Badge libelle="Nouveau".to_string() ton=TonEtat::Info/> })}
                    <p class="documents__note">
                        {libelle_role(&e.role)}" · "
                        {if e.type_espace == "personnel" { "Personnel".to_string() } else { format!("{} membre(s)", e.nb_membres) }}
                        " · "{taille_lisible(e.octets_utilises)}" sur "{taille_lisible(e.quota_octets)}
                    </p>
                    <p class="documents__note">"Activité : "{date_heure_paris(e.derniere_activite_le)}</p>
                </li>
            }).collect_view()}
        </ul>
    }
}

#[component]
fn ListePartages(partages: Vec<PartageRecu>) -> impl IntoView {
    if partages.is_empty() {
        return view! { <EtatVide titre="Rien pour l'instant" message="Les fichiers et dossiers que des collègues vous partagent apparaîtront ici."/> }.into_any();
    }
    view! {
        <ul class="documents__lignes">
            {partages.into_iter().map(|p| {
                let adresse = format!("{ADRESSE}/{}?dossier={}", p.espace_id, p.dossier_id.unwrap_or_default());
                let fichier = p.element_id.filter(|_| p.dossier_id.is_none());
                view! {
                    <li>
                        {match fichier {
                            Some(id) => view! { <BoutonTelecharger element=id nom=p.nom.clone()/> }.into_any(),
                            None => view! { <A href=adresse>{p.nom.clone()}</A> }.into_any(),
                        }}
                        {(!p.vu).then(|| view! { <Badge libelle="Nouveau".to_string() ton=TonEtat::Info/> })}
                        <span class="documents__note">
                            "Partagé par "{p.de_nom.clone()}" · "{libelle_droit(&p.droit)}
                            {p.fin.map(|f| format!(" · jusqu'au {}", crate::noyau::temps::date_complete(f)))}
                        </span>
                    </li>
                }
            }).collect_view()}
        </ul>
    }
    .into_any()
}
