//! `/web/rgpd/archives` : préparer un versement, le télécharger, noter son envoi et l'accusé de réception.

use ent_web_api::conservation_types::{
    AccuserVersementReq, ArchivesDto, ConservationMotifReq, PieceJointeReq, PreparerVersementReq,
    TransmettreVersementReq, VersementDto,
};
use ent_web_ui::{
    Alerte, Badge, Bouton, ChampTexte, EnTetePage, EtatVide, Niveau, Squelette, TonEtat, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;

use super::commun::{ChampPiece, GesteAvecMotif};
use super::modele::{
    date_saisie, le_jour, libelle_etat_versement, taille_lisible, texte_recevable,
};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::date_heure_phrase;

#[component]
pub fn PageArchives() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let donnees = LocalResource::new(move || {
        let _ = version.get();
        async { session::client().rgpd_archives().await }
    });
    view! {
        <Title text="Archives"/>
        <EnTetePage
            surtitre="Protection des données".to_string()
            titre="Archives".to_string()
            sous_titre="ScolIA prépare les versements. Ce n'est pas un système d'archivage électronique.".to_string()
        />
        <p><a href="/web/rgpd">"Retour à la protection des données"</a></p>
        <div class="rgpd-retour"><RetourEcriture ecriture=ecriture/></div>
        {move || match donnees.get() {
            None => view! { <Squelette lignes=5 libelle="Chargement des versements…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/>
            }.into_any(),
            Some(Ok(a)) => view! { <Contenu a=a ecriture=ecriture/> }.into_any(),
        }}
    }
}

#[component]
fn Contenu(a: ArchivesDto, ecriture: Ecriture) -> impl IntoView {
    let peut = a.peut_verser;
    let service = RwSignal::new(String::new());
    let preparer = move |annee_id| {
        let Some(service) = texte_recevable(&service.get_untracked(), 2, 200) else {
            return ecriture
                .erreur
                .set(Some("Donnez le nom du service d'archives.".into()));
        };
        let b = PreparerVersementReq {
            lot_id: None,
            annee_id: Some(annee_id),
            service,
        };
        ecriture.lancer(async move {
            session::client().rgpd_archives_preparer(&b).await?;
            Ok("Versement préparé.".to_string())
        });
    };
    let registres = a.registres;
    let versements = a.versements;
    view! {
        <section class="classe-section" aria-labelledby="arc-registres">
            <h2 id="arc-registres">"Listes d'élèves des années closes"</h2>
            {if registres.is_empty() {
                view! { <p class="texte-attenue">"Aucune année close pour le moment."</p> }.into_any()
            } else {
                view! {
                    {peut.then(|| view! {
                        <ChampTexte id="arc-service" libelle="Service d'archives qui recevra" valeur=service
                            placeholder="Archives départementales"/>
                    })}
                    <ul class="ui-liste">
                        {registres.into_iter().map(|r| {
                            let annee = r.annee_id;
                            let accessible = format!("Préparer le versement de l'année {}", r.libelle);
                            view! {
                                <li class="ui-liste__element">
                                    <div class="ui-liste__principal">
                                        <span class="ui-liste__titre">{r.libelle}</span>
                                        <span class="ui-liste__detail">{format!("Élèves : {}", r.eleves)}</span>
                                    </div>
                                    {if r.verse {
                                        view! { <Badge libelle="Déjà préparé" ton=TonEtat::Ok/> }.into_any()
                                    } else if peut {
                                        view! {
                                            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours
                                                libelle_accessible=accessible
                                                on_click=Callback::new(move |_| preparer(annee))>
                                                "Préparer"
                                            </Bouton>
                                        }.into_any()
                                    } else {
                                        view! { <span class="texte-attenue">"Pas encore préparé"</span> }.into_any()
                                    }}
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any()
            }}
        </section>
        <section class="classe-section" aria-labelledby="arc-versements">
            <h2 id="arc-versements">"Versements"</h2>
            {if versements.is_empty() {
                view! { <EtatVide titre="Aucun versement préparé"/> }.into_any()
            } else {
                view! {
                    {versements.into_iter().map(|v| view! {
                        <Versement v=v peut=peut ecriture=ecriture/>
                    }).collect_view()}
                }.into_any()
            }}
        </section>
    }
}

#[component]
fn Versement(v: VersementDto, peut: bool, ecriture: Ecriture) -> impl IntoView {
    let id = v.id;
    let etat = v.etat.clone();
    let annulable = peut && matches!(etat.as_str(), "prepare" | "transmis");
    let ton = match etat.as_str() {
        "accuse" => TonEtat::Ok,
        "annule" => TonEtat::Neutre,
        _ => TonEtat::Avertissement,
    };
    let annuler = Callback::new(move |motif: String| {
        ecriture.lancer(async move {
            session::client()
                .rgpd_archives_annuler(id, &ConservationMotifReq { motif })
                .await?;
            Ok("Versement annulé.".to_string())
        })
    });
    let titre_annuler = format!("Annuler : {}", v.libelle);
    view! {
        <article class="rgpd-carte">
            <h3>{v.libelle.clone()}" "<Badge libelle=libelle_etat_versement(&v.etat) ton=ton/></h3>
            <p>{format!("{}. Éléments : {}. Préparé le {}.", v.service, v.objets, date_heure_phrase(v.cree_le))}</p>
            {v.transmis_le.map(|d| view! { <p>{format!("Transmis le {}.", le_jour(d))}</p> })}
            {v.accuse_le.map(|d| view! {
                <p>{format!("Accusé {} du {}. Le paquet a été retiré d'ici ; le bordereau reste.", v.accuse_reference.clone().unwrap_or_default(), le_jour(d))}</p>
            })}
            {(etat != "annule").then(|| view! {
                <div class="rgpd-carte__actions">
                    {(etat != "accuse").then(|| view! {
                        <a class="ui-btn ui-btn--secondaire" href=format!("/web/api/rgpd/archives/{id}/paquet.zip") download="versement.zip">
                            {format!("Télécharger le paquet ({})", taille_lisible(v.taille_octets))}
                        </a>
                    })}
                    <a class="ui-btn ui-btn--secondaire" href=format!("/web/api/rgpd/archives/{id}/bordereau.pdf") download="bordereau.pdf">"Bordereau en PDF"</a>
                </div>
            })}
            <details>
                <summary>"Empreinte du paquet"</summary>
                <p class="texte-attenue">{v.empreinte.clone()}</p>
            </details>
            {(peut && etat == "prepare").then(|| view! { <Transmission id=id ecriture=ecriture/> })}
            {(peut && etat == "transmis").then(|| view! { <Accuse id=id ecriture=ecriture/> })}
            {annulable.then(|| view! {
                <GesteAvecMotif id=format!("arc-annulation-{id}") titre=titre_annuler ecriture=ecriture
                    on_valider=annuler/>
            })}
        </article>
    }
}

#[component]
fn Transmission(id: uuid::Uuid, ecriture: Ecriture) -> impl IntoView {
    let date = RwSignal::new(String::new());
    let envoyer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let Some(le) = date_saisie(&date.get_untracked()) else {
            return ecriture.erreur.set(Some("Donnez la date d'envoi.".into()));
        };
        ecriture.lancer(async move {
            session::client()
                .rgpd_archives_transmettre(id, &TransmettreVersementReq { le })
                .await?;
            Ok("Envoi noté.".to_string())
        });
    };
    view! {
        <Alerte niveau=Niveau::Info titre="ScolIA n'envoie rien. Envoyez le paquet vous-même, puis notez la date.".to_string()/>
        <form class="rgpd-ligne" novalidate on:submit=envoyer>
            <ChampTexte id=format!("arc-transmis-{id}") libelle="Envoyé le" valeur=date genre="date"/>
            <Bouton soumettre=true en_cours=ecriture.en_cours>"Noter l'envoi"</Bouton>
        </form>
    }
}

#[component]
fn Accuse(id: uuid::Uuid, ecriture: Ecriture) -> impl IntoView {
    let reference = RwSignal::new(String::new());
    let date = RwSignal::new(String::new());
    let piece = RwSignal::new(None::<PieceJointeReq>);
    let envoyer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let Some(reference) = texte_recevable(&reference.get_untracked(), 2, 200) else {
            return ecriture
                .erreur
                .set(Some("Donnez la référence de l'accusé.".into()));
        };
        let Some(le) = date_saisie(&date.get_untracked()) else {
            return ecriture
                .erreur
                .set(Some("Donnez la date de l'accusé.".into()));
        };
        let b = AccuserVersementReq {
            reference,
            le,
            piece: piece.get_untracked(),
        };
        ecriture.lancer(async move {
            session::client().rgpd_archives_accuser(id, &b).await?;
            Ok("Accusé de réception noté.".to_string())
        });
    };
    view! {
        <form class="rgpd-formulaire" novalidate on:submit=envoyer>
            <ChampTexte id=format!("arc-accuse-ref-{id}") libelle="Référence de l'accusé" valeur=reference requis=true/>
            <ChampTexte id=format!("arc-accuse-date-{id}") libelle="Reçu le" valeur=date genre="date" requis=true/>
            <ChampPiece id=format!("arc-accuse-piece-{id}") libelle="Document (facultatif)" piece=piece/>
            <div class="rgpd-carte__actions">
                <Bouton soumettre=true en_cours=ecriture.en_cours>"Noter l'accusé de réception"</Bouton>
            </div>
        </form>
    }
}
