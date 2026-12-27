//! Dossier d'arrivée (socle 6, lot P16, PRS-116 à PRS-118). Deux écrans :
//!
//! * `/web/personnels/dossier-arrivee` : la personne connectée fournit ses pièces et signe son procès-verbal d'installation ;
//! * `/web/personnels/agents/:id/dossier-arrivee` : la gestion des personnels constate la prise de fonctions, demande les pièces et
//!   les vérifie une par une.
//!
//! Le serveur reste l'autorité : droits, antivirus, contrôle, signature.

pub mod modele;

use ent_types::personnels_installation::*;
use ent_web_api::ApiError;
use ent_web_ui::{
    AccesRefuse, Alerte, Badge, Bouton, Case, ChampTexte, EnTetePage, EtatVide, LienBouton, Niveau,
    Selection, Squelette, Taille, Variante,
};
use leptos::prelude::*;
use leptos::task::spawn_local;
use leptos_meta::Title;
use leptos_router::hooks::use_params_map;
use uuid::Uuid;

use crate::modules::cahier::fichiers::{lire_fichier_choisi, Lecture};
use crate::noyau::coquille::{use_droits, use_droits_moteur};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::navigation::MON_ESPACE_PERSONNEL;
use crate::noyau::temps::{aujourdhui, date_longue};
use crate::noyau::{session, webauthn};
use modele::{
    a_deposer, etat_piece, lire_date, precision, reste, statut_pv, types_restants, MOTIFS_REFUS,
};

#[component]
pub fn PageMonDossierArrivee() -> impl IntoView {
    let droits = use_droits();
    let ctx = session::use_session();
    view! {
        <Title text="Mon dossier d'arrivée"/>
        <EnTetePage
            surtitre="Personnels".to_string()
            titre="Mon dossier d'arrivée".to_string()
            sous_titre="Les pièces demandées par l'établissement et votre procès-verbal d'installation.".to_string()
        />
        {move || match ctx.moi.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ctx.moi.refetch())/> }.into_any(),
            Some(Ok(_)) if !droits.get().personnel => {
                view! { <AccesRefuse message="Cette page est réservée au personnel de l'établissement."/> }.into_any()
            }
            Some(Ok(_)) => view! { <Dossier agent=None/> }.into_any(),
        }}
    }
}

#[component]
pub fn PageDossierArriveeAgent() -> impl IntoView {
    let droits = use_droits();
    let moteur = use_droits_moteur();
    let ctx = session::use_session();
    let params = use_params_map();
    let agent = move || {
        params
            .read()
            .get("id")
            .and_then(|s| Uuid::parse_str(&s).ok())
    };
    view! {
        <Title text="Dossier d'arrivée"/>
        <EnTetePage
            surtitre="Personnels".to_string()
            titre="Dossier d'arrivée".to_string()
            sous_titre="La prise de fonctions, le procès-verbal et les pièces à vérifier.".to_string()
        />
        {move || match ctx.moi.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ctx.moi.refetch())/> }.into_any(),
            Some(Ok(_)) if !droits.get().personnel || !moteur.get().peut_gerer_personnels() => {
                view! { <AccesRefuse message="Le dossier d'arrivée d'un agent est réservé à la gestion des personnels."/> }.into_any()
            }
            Some(Ok(_)) => match agent() {
                Some(id) => view! { <Dossier agent=Some(id)/> }.into_any(),
                None => view! { <EtatVide titre="Agent introuvable" message="L'adresse ne désigne aucun agent."/> }.into_any(),
            },
        }}
    }
}

/// `agent` : la gestion ouvre le dossier de quelqu'un ; sinon chacun ouvre le sien.
#[component]
fn Dossier(agent: Option<Uuid>) -> impl IntoView {
    let lu = LocalResource::new(move || async move {
        match agent {
            Some(id) => session::client().dossier_arrivee(id).await,
            None => session::client().mon_dossier_arrivee().await,
        }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| lu.refetch()));
    let gestion = agent.is_some();
    view! {
        <RetourEcriture ecriture=ecriture/>
        {move || match lu.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement du dossier…"/> }.into_any(),
            Some(Err(ApiError::Interdit(_))) if !gestion => {
                view! { <EtatVide titre="Aucun dossier" message="Votre compte n'est pas rattaché à une fiche du personnel."/> }.into_any()
            }
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| lu.refetch())/> }.into_any(),
            Some(Ok(d)) => view! { <Contenu d=d gestion=gestion ecriture=ecriture/> }.into_any(),
        }}
    }
}

#[component]
fn Contenu(d: DossierArriveeDto, gestion: bool, ecriture: Ecriture) -> impl IntoView {
    let manque = reste(&d);
    let restants = types_restants(&d);
    let agent = d.agent_id;
    let vide = d.pieces.is_empty();
    let sans_contact = !d.a_un_contact_urgence && !gestion;
    view! {
        <section class="anp-section" aria-labelledby="da-etat">
            <h2 id="da-etat" class="vs-section-titre">{d.agent.clone()}</h2>
            {if d.complet {
                view! { <Alerte niveau=Niveau::Succes titre="Le dossier est complet."/> }.into_any()
            } else {
                view! { <Alerte niveau=Niveau::Info titre=format!("Il manque : {}.", manque.join(", ").to_lowercase())/> }.into_any()
            }}
            {sans_contact.then(|| view! {
                <p><LienBouton href=MON_ESPACE_PERSONNEL.to_string() variante=Variante::Secondaire>"Ajouter un contact d'urgence"</LienBouton></p>
            })}
        </section>
        <Installation d=d.clone() gestion=gestion ecriture=ecriture/>
        <section class="anp-section" aria-labelledby="da-pieces">
            <h2 id="da-pieces" class="vs-section-titre">"Pièces"</h2>
            {vide.then(|| view! { <p class="texte-attenue">"Aucune pièce n'est demandée pour le moment."</p> })}
            <ul class="anp-liste">
                {d.pieces.into_iter().map(|p| view! { <Piece p=p gestion=gestion ecriture=ecriture/> }).collect_view()}
            </ul>
            {(gestion && !restants.is_empty()).then(|| view! { <Demander agent=agent types=restants ecriture=ecriture/> })}
        </section>
    }
}

#[component]
fn Installation(d: DossierArriveeDto, gestion: bool, ecriture: Ecriture) -> impl IntoView {
    let date = RwSignal::new(
        d.installe_le
            .or(d.du)
            .unwrap_or_else(aujourdhui)
            .to_string(),
    );
    let pv = RwSignal::new(true);
    let engagement = d.engagement_id;
    let enregistrer = Callback::new(move |_| {
        ecriture.lancer(async move {
            let Some(engagement) = engagement else {
                return Err(ApiError::Invalide("aucun engagement à installer".into()));
            };
            let installe_le = lire_date(&date.get_untracked())
                .ok_or_else(|| ApiError::Invalide("choisissez une date".into()))?;
            let b = InstallerBody {
                installe_le,
                proces_verbal: pv.get_untracked(),
            };
            session::client().installer_agent(engagement, &b).await?;
            Ok("Prise de fonctions enregistrée.".to_string())
        });
    });
    let phrase = match (d.installe_le, d.du) {
        (Some(i), _) => format!("Prise de fonctions le {}.", date_longue(i)),
        (None, Some(du)) => format!(
            "Début prévu le {} ; la prise de fonctions n'est pas encore constatée.",
            date_longue(du)
        ),
        _ => "Aucun engagement en cours ou à venir.".to_string(),
    };
    view! {
        <section class="anp-section" aria-labelledby="da-installation">
            <h2 id="da-installation" class="vs-section-titre">"Prise de fonctions"</h2>
            <p>{phrase}</p>
            {d.proces_verbal.map(|p| view! { <ProcesVerbal p=p ecriture=ecriture/> })}
            {(gestion && engagement.is_some()).then(|| view! {
                <details>
                    <summary>"Enregistrer ou corriger la prise de fonctions"</summary>
                    <ChampTexte id="da-date" libelle="Premier jour réellement travaillé" genre="date" valeur=date/>
                    <Case id="da-pv" libelle="Établir le procès-verbal d'installation et l'envoyer à signer" coche=pv/>
                    <p class="texte-attenue">"L'agent signe, puis la direction. Corriger la date annule un procès-verbal encore à signer et en prépare un nouveau."</p>
                    <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=enregistrer>"Enregistrer"</Bouton>
                </details>
            })}
        </section>
    }
}

#[component]
fn ProcesVerbal(p: ProcesVerbalDto, ecriture: Ecriture) -> impl IntoView {
    let id = p.id;
    let (libelle, ton) = statut_pv(&p.statut);
    let signer = Callback::new(move |_| {
        ecriture.lancer(async move {
            let client = session::client();
            let defi = client.installation_defi(id).await?;
            let preuve = webauthn::signer_defi(&defi.options)
                .await
                .map_err(|m| ApiError::Invalide(format!("passkey non validée : {m}")))?;
            client.installation_signer(id, defi.defi_id, preuve).await?;
            Ok("Procès-verbal signé.".to_string())
        });
    });
    view! {
        <div class="anp-ligne">
            <span>"Procès-verbal d'installation"</span>
            <Badge libelle=libelle ton=ton/>
            <a class="ui-btn ui-btn--secondaire" target="_blank" rel="noopener" href=format!("/web/api/personnels/moi/installations/{id}/pdf")>"Lire le procès-verbal (nouvel onglet)"</a>
            {p.a_mon_tour.then(|| view! {
                <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=signer>"Signer avec ma passkey"</Bouton>
            })}
        </div>
    }
}

#[component]
fn Piece(p: PieceArriveeDto, gestion: bool, ecriture: Ecriture) -> impl IntoView {
    let (libelle, ton) = etat_piece(&p.etat);
    let detail = precision(&p);
    let depot = !gestion && a_deposer(&p);
    let controle = gestion && p.etat == "a_controler";
    let annulable = gestion && a_deposer(&p);
    let conseil = (depot && !p.conseil.is_empty()).then(|| p.conseil.clone());
    let lisible = p
        .piece_id
        .filter(|_| matches!(p.etat.as_str(), "a_controler" | "acceptee" | "refusee"));
    let demande = p.demande_id;
    let nom = p.libelle.clone();
    let retirer = format!("Ne plus demander : {nom}");
    view! {
        <li class="anp-ligne">
            <strong>{p.libelle}</strong>
            <Badge libelle=libelle ton=ton/>
            {detail.map(|t| view! { <span class="texte-attenue">{t}</span> })}
            {conseil.map(|t| view! { <span class="texte-attenue">{t}</span> })}
            {lisible.map(|id| view! {
                <a class="ui-btn ui-btn--secondaire" target="_blank" rel="noopener"
                    href=format!("/web/api/personnels/moi/dossier-arrivee/pieces/{id}")>{format!("Ouvrir : {nom} (nouvel onglet)")}</a>
            })}
            {depot.then(|| view! { <Deposer demande=demande ecriture=ecriture/> })}
            {controle.then(|| lisible.map(|id| view! { <Controler piece=id ecriture=ecriture/> }))}
            {annulable.then(|| view! {
                <Bouton taille=Taille::Compacte variante=Variante::Discret libelle_accessible=retirer
                    on_click=Callback::new(move |_| ecriture.lancer(async move {
                        session::client().dossier_arrivee_annuler(demande).await?;
                        Ok("Pièce retirée de la demande.".to_string())
                    }))>"Ne plus demander"</Bouton>
            })}
        </li>
    }
}

/// Un PDF, ou plusieurs photos ajoutées page après page.
#[component]
fn Deposer(demande: Uuid, ecriture: Ecriture) -> impl IntoView {
    let champ = NodeRef::<leptos::html::Input>::new();
    let pages = RwSignal::new(Vec::<(String, Vec<u8>)>::new());
    let erreur = RwSignal::new(None::<String>);
    let id = format!("da-f-{demande}");
    let pour = id.clone();
    let choisir = move |_| {
        let Some(input) = champ.get() else { return };
        spawn_local(async move {
            match lire_fichier_choisi(&input).await {
                Lecture::Aucun => {}
                Lecture::Fichier(f) => {
                    erreur.set(None);
                    pages.update(|p| p.push((f.nom, f.octets)));
                }
                Lecture::Refuse(m) => erreur.set(Some(m)),
            }
            input.set_value("");
        });
    };
    let envoyer = Callback::new(move |_| {
        let contenu: Vec<Vec<u8>> = pages.get_untracked().into_iter().map(|p| p.1).collect();
        if contenu.is_empty() {
            erreur.set(Some("Choisissez d'abord un fichier (PDF ou photo).".into()));
            return;
        }
        ecriture.lancer(async move {
            session::client()
                .dossier_arrivee_deposer(demande, &contenu)
                .await?;
            pages.set(Vec::new());
            Ok("Pièce envoyée. L'établissement va la vérifier.".to_string())
        });
    });
    view! {
        <div>
            <label for=pour>"Un PDF, ou une photo par page"</label>
            <input id=id type="file" accept="application/pdf,image/png,image/jpeg" node_ref=champ on:change=choisir/>
            {move || erreur.get().map(|m| view! { <p class="ui-champ__erreur" role="alert">{m}</p> })}
            {move || {
                let l = pages.get();
                (!l.is_empty()).then(|| view! {
                    <p>{format!("Prêt à envoyer : {}", l.iter().map(|p| p.0.clone()).collect::<Vec<_>>().join(", "))}</p>
                    <Bouton variante=Variante::Discret on_click=Callback::new(move |_| pages.set(Vec::new()))>"Recommencer"</Bouton>
                })
            }}
            <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=envoyer>"Envoyer la pièce"</Bouton>
        </div>
    }
}

#[component]
fn Controler(piece: Uuid, ecriture: Ecriture) -> impl IntoView {
    let fin = RwSignal::new(String::new());
    let motif = RwSignal::new(MOTIFS_REFUS[0].0.to_string());
    let commentaire = RwSignal::new(String::new());
    let decider = move |accepter: bool| {
        let texte = commentaire.get_untracked();
        let b = ControlerPieceArriveeBody {
            accepter,
            valable_jusqu_au: accepter.then(|| lire_date(&fin.get_untracked())).flatten(),
            motif: (!accepter).then(|| motif.get_untracked()),
            commentaire: (!accepter && !texte.trim().is_empty()).then_some(texte),
        };
        ecriture.lancer(async move {
            session::client()
                .dossier_arrivee_controler(piece, &b)
                .await?;
            Ok(match b.accepter {
                true => "Pièce acceptée.".to_string(),
                false => "Pièce refusée : la personne est prévenue.".to_string(),
            })
        });
    };
    let options = MOTIFS_REFUS
        .iter()
        .map(|(c, l)| (c.to_string(), l.to_string()))
        .collect::<Vec<_>>();
    view! {
        <div>
            <ChampTexte id=format!("da-fin-{piece}") libelle="Valable jusqu'au" genre="date" valeur=fin aide="Seulement si une date figure sur la pièce."/>
            <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| decider(true))>"Accepter"</Bouton>
            <details>
                <summary>"Refuser"</summary>
                <Selection id=format!("da-motif-{piece}") libelle="Motif" valeur=motif options=options/>
                <ChampTexte id=format!("da-com-{piece}") libelle="Précision" valeur=commentaire aide="Obligatoire pour « autre »."/>
                <Bouton variante=Variante::Danger en_cours=ecriture.en_cours on_click=Callback::new(move |_| decider(false))>"Refuser la pièce"</Bouton>
            </details>
        </div>
    }
}

#[component]
fn Demander(agent: Uuid, types: Vec<TypePieceArriveeDto>, ecriture: Ecriture) -> impl IntoView {
    let echeance = RwSignal::new(String::new());
    let choix: Vec<(TypePieceArriveeDto, RwSignal<bool>)> = types
        .into_iter()
        .map(|t| {
            let coche = RwSignal::new(t.conseillee);
            (t, coche)
        })
        .collect();
    let pour_envoi = choix.clone();
    let envoyer = Callback::new(move |_| {
        let b = DemanderPiecesBody {
            types: pour_envoi
                .iter()
                .filter(|(_, c)| c.get_untracked())
                .map(|(t, _)| t.code.clone())
                .collect(),
            echeance: lire_date(&echeance.get_untracked()),
        };
        ecriture.lancer(async move {
            session::client()
                .dossier_arrivee_demander(agent, &b)
                .await?;
            Ok("Demande envoyée : la personne est prévenue.".to_string())
        });
    });
    view! {
        <details>
            <summary>"Demander des pièces"</summary>
            <p class="texte-attenue">"Les pièces habituelles pour ce type d'engagement sont déjà cochées. Le relevé bancaire et la carte Vitale se demandent dans le dossier de paie."</p>
            {choix.into_iter().map(|(t, coche)| view! { <Case id=format!("da-t-{}", t.code) libelle=t.libelle coche=coche/> }).collect_view()}
            <ChampTexte id="da-echeance" libelle="À fournir avant le" genre="date" valeur=echeance aide="Facultatif."/>
            <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=envoyer>"Envoyer la demande"</Bouton>
        </details>
    }
}
