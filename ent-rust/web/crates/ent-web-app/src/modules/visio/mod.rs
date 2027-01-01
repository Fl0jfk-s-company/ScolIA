//! Visioconférence (socle 33, lot VI1) : « Aujourd'hui en visio », la salle d'un rendez-vous, d'un cours ou d'une
//! réunion, l'appel depuis une conversation, et la page de l'invité sans compte.
//!
//! Le serveur décide de tout. Le jeton du serveur média va de la réponse à l'îlot média sans passer par un signal.

mod charte;
mod continuite;
pub mod continuite_modele;
mod distance;
mod exploitation;
pub mod media;
pub mod modele;
mod outils;
mod salle;

use ent_web_api::{AppelEntrantVisio, SalleDuJourVisio};
use ent_web_ui::{
    Alerte, Bouton, EnTetePage, EtatVide, LienBouton, Niveau, Squelette, Taille, Variante,
};
use leptos::prelude::*;
use leptos::task::spawn_local;
use leptos_meta::Title;
use leptos_router::hooks::{use_location, use_params_map};
use uuid::Uuid;

use crate::noyau::coquille::use_droits;
use crate::noyau::ecriture::message_echec;
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::{a_paris, aujourdhui, date_heure_paris};
pub use continuite::PageContinuite;
pub use exploitation::PageExploitationVisio;
use modele::{
    avec_qui, libelle_contexte, lire_invitation, mien_a_venir, page_contexte, page_decrocher,
    page_salle, Source, CONTEXTES,
};
use salle::SalleVisio;

/// La sonnerie dure peu : la liste des appels se relit souvent.
const RELECTURE_APPELS_S: u64 = 5;

// ---------------------------------------------------------------------------
// Aujourd'hui en visio
// ---------------------------------------------------------------------------

#[component]
pub fn PageVisio() -> impl IntoView {
    let droits = use_droits();
    let personnel = Memo::new(move |_| droits.get().personnel);
    let famille = Memo::new(move |_| droits.get().portail_famille);
    view! {
        <Title text="Visio"/>
        <EnTetePage
            surtitre="Agenda".to_string()
            titre="Aujourd'hui en visio".to_string()
            sous_titre="Cours à distance, rendez-vous, réunions et conseils du jour. La salle ouvre quelques minutes avant l'heure.".to_string()
        />
        {move || personnel.get().then(|| view! { <AppelsEntrants/> <distance::SuiviDistance/> })}
        <charte::CharteVisio/>
        <SallesDuJour/>
        {move || famille.get().then(|| view! { <RendezVousFamille/> })}
        <p><a href="/web/visio/continuite">"Continuité pédagogique"</a></p>
        <p><a href="/web/visio/exploitation">"Mes connexions et usage de la visio"</a></p>
        {move || personnel.get().then(|| view! {
            <p><a href="/web/collegues">"Appeler des collègues : ouvrez une conversation entre collègues"</a></p>
        })}
        <section class="ra-section" aria-labelledby="visio-manque">
            <h2 id="visio-manque" class="vs-section-titre">"Pas encore disponible"</h2>
            <ul>
                <li>"Voir ou entendre quelqu'un tant que le serveur de visioconférence n'est pas installé."</li>
                <li>"Être prévenu d'un appel en dehors de cette page."</li>
                <li>"Enregistrer une séance : rien n'est enregistré."</li>
            </ul>
        </section>
    }
}

#[component]
fn AppelsEntrants() -> impl IntoView {
    let appels = RwSignal::new(Vec::<AppelEntrantVisio>::new());
    let erreur = RwSignal::new(None::<String>);
    let relire = move || {
        spawn_local(async move {
            // Une relecture manquée se rattrape à la suivante.
            if let Ok(l) = session::client().visio_appels_entrants().await {
                if appels.try_with_untracked(|a| *a != l) == Some(true) {
                    appels.set(l);
                }
            }
        });
    };
    Effect::new(move |_| {
        relire();
        if let Ok(h) =
            set_interval_with_handle(relire, std::time::Duration::from_secs(RELECTURE_APPELS_S))
        {
            on_cleanup(move || h.clear());
        }
    });
    let refuser = move |appel: Uuid| {
        erreur.set(None);
        spawn_local(async move {
            if let Err(e) = session::client().visio_refuser_appel(appel).await {
                let _ = erreur.try_set(Some(message_echec(e)));
            }
            relire();
        });
    };
    view! {
        {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
        {move || {
            let l = appels.get();
            (!l.is_empty()).then(|| view! {
                <section class="ra-section" aria-labelledby="visio-appels">
                    <h2 id="visio-appels" class="vs-section-titre">"On vous appelle"</h2>
                    <ul class="jvs-liste">
                        {l.into_iter().map(|a| {
                            let id = a.appel_id;
                            view! {
                                <li class="jvs-ligne">
                                    <span><strong>{a.appelant}</strong>{format!(" · {}", date_heure_paris(a.le))}</span>
                                    <span class="ra-actions">
                                        <LienBouton href=page_decrocher(id) variante=Variante::Primaire taille=Taille::Compacte>"Répondre"</LienBouton>
                                        <Bouton variante=Variante::Discret taille=Taille::Compacte on_click=Callback::new(move |_| refuser(id))>"Refuser"</Bouton>
                                    </span>
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                </section>
            })
        }}
    }
}

/// Salles du jour, avec le nom de la famille pour les rendez-vous d'un enseignant.
async fn salles_du_jour(
    enseignant: bool,
) -> Result<Vec<(SalleDuJourVisio, String)>, ent_web_api::ApiError> {
    let client = session::client();
    let salles = client.visio_du_jour(aujourdhui()).await?;
    let creneaux = if enseignant && salles.iter().any(|s| s.contexte == "rdv") {
        client.mes_creneaux_rencontre().await?
    } else {
        Vec::new()
    };
    Ok(salles
        .into_iter()
        .map(|s| {
            let libelle = creneaux
                .iter()
                .find(|c| c.creneau_id == s.contexte_id)
                .map_or_else(|| libelle_contexte(&s.contexte).to_string(), avec_qui);
            (s, libelle)
        })
        .collect())
}

#[component]
fn SallesDuJour() -> impl IntoView {
    let droits = use_droits();
    let enseignant = Memo::new(move |_| droits.get().mes_classes);
    let salles = LocalResource::new(move || salles_du_jour(enseignant.get()));
    view! {
        <section class="ra-section" aria-labelledby="visio-jour">
            <h2 id="visio-jour" class="vs-section-titre">"Mes salles du jour"</h2>
            {move || match salles.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des salles…"/> }.into_any(),
                Some(Err(e)) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| salles.refetch())/>
                }
                .into_any(),
                Some(Ok(l)) if l.is_empty() => view! {
                    <EtatVide titre="Aucune salle aujourd'hui" message="Vos cours à distance, rendez-vous et réunions en visio apparaissent ici le jour même."/>
                }
                .into_any(),
                Some(Ok(l)) => view! {
                    <ul class="jvs-liste">
                        {l.into_iter().map(|(s, qui)| view! {
                            <li class="jvs-ligne">
                                <span><strong>{date_heure_paris(s.debut)}</strong>{format!(" · {qui}")}</span>
                                <LienBouton href=page_contexte(&s.contexte, s.contexte_id) variante=Variante::Primaire taille=Taille::Compacte>
                                    {if s.hote { "Ouvrir la salle" } else { "Rejoindre" }}
                                </LienBouton>
                            </li>
                        }).collect_view()}
                    </ul>
                }
                .into_any(),
            }}
        </section>
    }
}

/// Un rendez-vous de la famille : créneau, heure, intitulé.
type RdvFamille = (Uuid, chrono::DateTime<chrono::Utc>, String);

async fn rendez_vous_famille() -> Result<Vec<RdvFamille>, ent_web_api::ApiError> {
    let client = session::client();
    let jour = aujourdhui();
    let mut sortie = Vec::new();
    for r in client.rencontres_famille().await? {
        for e in client.creneaux_famille(r.rencontre_id, r.eleve_id).await? {
            for c in e.creneaux.iter().filter(|c| mien_a_venir(c, jour)) {
                // Celui du jour est déjà dans les salles du jour.
                if a_paris(c.debut).date() != jour {
                    sortie.push((c.id, c.debut, format!("{} · {}", e.nom, r.eleve_prenom)));
                }
            }
        }
    }
    sortie.sort_by_key(|r| r.1);
    sortie.dedup_by_key(|r| r.0);
    Ok(sortie)
}

#[component]
fn RendezVousFamille() -> impl IntoView {
    let rdv = LocalResource::new(rendez_vous_famille);
    view! {
        <section class="ra-section" aria-labelledby="visio-famille">
            <h2 id="visio-famille" class="vs-section-titre">"Mes prochains rendez-vous"</h2>
            {move || match rdv.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des rendez-vous…"/> }.into_any(),
                Some(Err(e)) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| rdv.refetch())/>
                }
                .into_any(),
                Some(Ok(l)) if l.is_empty() => view! {
                    <EtatVide titre="Aucun autre rendez-vous réservé" message="Réservez un créneau depuis la page « Rendez-vous »."/>
                }
                .into_any(),
                Some(Ok(l)) => view! {
                    <ul class="jvs-liste">
                        {l.into_iter().map(|(id, debut, qui)| view! {
                            <li class="jvs-ligne">
                                <span><strong>{date_heure_paris(debut)}</strong>{format!(" · {qui}")}</span>
                                <LienBouton href=page_salle(id) variante=Variante::Secondaire taille=Taille::Compacte>
                                    "Préparer"
                                </LienBouton>
                            </li>
                        }).collect_view()}
                    </ul>
                }
                .into_any(),
            }}
        </section>
    }
}

// ---------------------------------------------------------------------------
// Les pages de salle
// ---------------------------------------------------------------------------

#[component]
fn PageDeSalle(
    titre: &'static str,
    /// Lit la source dans l'adresse ; `None` si elle n'est pas valable.
    source: Callback<(), Option<Source>>,
) -> impl IntoView {
    view! {
        <Title text=titre/>
        <EnTetePage
            surtitre="Visio".to_string()
            titre=titre.to_string()
            sous_titre="Caméra jamais obligatoire. Rien n'est enregistré.".to_string()
        />
        {move || match source.run(()) {
            Some(source) => view! { <SalleVisio source=source/> }.into_any(),
            None => view! { <EtatVide titre="Salle introuvable" message="L'adresse de cette salle n'est pas valable."/> }.into_any(),
        }}
        <p><a href="/web/visio">"Retour à « Aujourd'hui en visio »"</a></p>
    }
}

/// Paramètre `nom` de l'adresse, lu comme identifiant.
fn parametre(nom: &'static str) -> impl Fn() -> Option<Uuid> + Copy {
    let params = use_params_map();
    move || params.get().get(nom).and_then(|v| Uuid::parse_str(&v).ok())
}

#[component]
pub fn PageSalleRdv() -> impl IntoView {
    let id = parametre("id");
    let source = Callback::new(move |_| {
        id().map(|id| Source::Salle {
            contexte: "rdv".into(),
            id,
        })
    });
    view! { <PageDeSalle titre="Rendez-vous en visio" source=source/> }
}

#[component]
pub fn PageSalleContexte() -> impl IntoView {
    let id = parametre("id");
    let params = use_params_map();
    let source = Callback::new(move |_| {
        let contexte = params.get().get("contexte")?;
        if !CONTEXTES.contains(&contexte.as_str()) {
            return None;
        }
        id().map(|id| Source::Salle { contexte, id })
    });
    let seance = Memo::new(move |_| {
        (params.get().get("contexte").as_deref() == Some("seance"))
            .then(id)
            .flatten()
    });
    let droits = use_droits();
    view! {
        <PageDeSalle titre="Salle en visio" source=source/>
        {move || seance.get().filter(|_| droits.get().personnel).map(|s| view! { <PresenceProposee seance=s/> })}
    }
}

/// Après le cours : qui s'est connecté, et combien de temps. Une proposition pour l'appel, jamais l'appel lui-même.
#[component]
fn PresenceProposee(seance: Uuid) -> impl IntoView {
    let presence =
        LocalResource::new(
            move || async move { session::client().visio_presence_seance(seance).await },
        );
    view! {
        <section class="ra-section" aria-labelledby="visio-presence">
            <h2 id="visio-presence" class="vs-section-titre">"Présence constatée"</h2>
            <p class="texte-attenue">"Disponible quand la salle est fermée. Elle aide à faire l'appel, qu'elle ne remplit pas."</p>
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| presence.refetch())>"Actualiser"</Bouton>
            {move || match presence.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement de la présence…"/> }.into_any(),
                // Ce n'est pas votre cours : rien à montrer.
                Some(Err(e)) => view! { <p class="texte-attenue">{message_echec(e)}</p> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Pas encore de visio terminée pour ce cours."</p> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="jvs-liste">
                        {l.into_iter().map(|p| view! {
                            <li class="jvs-ligne">
                                <span><strong>{p.nom}</strong>{format!(" · {} · {} min", modele::libelle_presence(&p.statut), p.minutes)}</span>
                            </li>
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
    }
}

#[component]
pub fn PageAppelConversation() -> impl IntoView {
    let id = parametre("id");
    let source = Callback::new(move |_| id().map(Source::Appeler));
    view! { <PageDeSalle titre="Appel en visio" source=source/> }
}

#[component]
pub fn PageDecrocher() -> impl IntoView {
    let id = parametre("id");
    let source = Callback::new(move |_| id().map(Source::Decrocher));
    view! { <PageDeSalle titre="Appel reçu" source=source/> }
}

// ---------------------------------------------------------------------------
// L'invité sans compte (page publique, hors coquille)
// ---------------------------------------------------------------------------

#[component]
pub fn PageInvitationVisio() -> impl IntoView {
    let fragment = use_location().hash;
    let lien = RwSignal::new(String::new());
    let code = RwSignal::new(String::new());
    let lu = RwSignal::new(None::<bool>);
    // Le fragment n'existe que dans le navigateur : il se lit après l'hydratation.
    Effect::new(move |_| {
        let l = lire_invitation(&fragment.get());
        lu.set(Some(l.is_some()));
        lien.set(l.unwrap_or_default());
    });
    view! {
        <Title text="Invitation à une visio"/>
        <main id="contenu" class="stg-lien">
            <EnTetePage
                titre="Invitation à une visio".to_string()
                sous_titre="Saisissez le code reçu avec le lien. Caméra jamais obligatoire, rien n'est enregistré.".to_string()
            />
            {move || match lu.get() {
                None => view! { <Squelette lignes=2 libelle="Lecture du lien…"/> }.into_any(),
                Some(false) => view! {
                    <Alerte niveau=Niveau::Erreur titre="Ce lien est incomplet. Ouvrez-le depuis le message reçu."/>
                }
                .into_any(),
                Some(true) => view! { <SalleVisio source=Source::Invite { lien, code }/> }.into_any(),
            }}
        </main>
    }
}
