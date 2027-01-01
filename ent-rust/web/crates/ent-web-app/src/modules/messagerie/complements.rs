//! Compléments de la messagerie (socle 16) : charte (MSG-129), écriture discrète d'un élève (MSG-128), mot de la famille
//! (MSG-121), documents joints par carte (CM-60), analyse et résumé (M13), droits et conservation (M11).
//! Tout est jugé par le serveur ; ces composants ne font que demander.

use ent_types::documents_coffre::FiltreRegistreDto;
use ent_web_ui::{
    Alerte, Bouton, ChampTexte, Confirmation, EnTetePage, EtatVide, Niveau, Selection, Squelette,
    Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use super::fichiers::enregistrer_telechargement;
use crate::noyau::ecriture::Ecriture;
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

/// La charte tant qu'elle n'est pas acceptée (rien ne s'affiche ensuite, et une panne ne bloque rien).
#[component]
pub fn BandeauCharte() -> impl IntoView {
    let charte = LocalResource::new(|| async { session::client().charte_messagerie().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| charte.refetch()));
    view! {
        {move || charte.get().and_then(Result::ok).filter(|c| !c.acceptee).map(|c| {
            let version = c.version;
            view! {
                <section class="carte" aria-labelledby="charte-titre">
                    <h2 id="charte-titre">"Les règles de la messagerie"</h2>
                    <p class="msg__corps">{c.texte.clone()}</p>
                    <Bouton on_click=Callback::new(move |_| ecriture.lancer(async move {
                        session::client().accepter_charte_messagerie(version).await?;
                        Ok("C'est noté.".to_string())
                    }))>"J'ai pris connaissance"</Bouton>
                </section>
            }
        })}
        {move || ecriture.erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
    }
}

/// Direction : publier le texte de la charte de l'établissement.
#[component]
pub fn ReglageCharte() -> impl IntoView {
    let texte = RwSignal::new(String::new());
    let charte = LocalResource::new(|| async { session::client().charte_messagerie().await });
    Effect::new(move |_| {
        if let Some(Ok(c)) = charte.get() {
            texte.set(c.texte);
        }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| charte.refetch()));
    view! {
        <section aria-labelledby="charte-reglage-titre">
            <h2 id="charte-reglage-titre">"Charte de la messagerie"</h2>
            <p>"Publier une nouvelle version la fait relire à tout le monde."</p>
            <ZoneTexte id="charte-texte" libelle="Texte, lisible par un élève" valeur=texte/>
            <Bouton on_click=Callback::new(move |_| {
                let t = texte.get_untracked();
                ecriture.lancer(async move {
                    session::client().publier_charte_messagerie(&t).await?;
                    Ok("Charte publiée.".to_string())
                });
            })>"Publier"</Bouton>
            {move || ecriture.erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
        </section>
    }
}

/// `/web/messages/me-confier` (élève) : écrire discrètement à un adulte.
#[component]
pub fn PageMeConfier() -> impl IntoView {
    let boites = LocalResource::new(|| async { session::client().boites_discretes().await });
    let choisie = RwSignal::new(String::new());
    let message = RwSignal::new(String::new());
    let envoye = RwSignal::new(None::<Uuid>);
    let ecriture = Ecriture::nouveau(Callback::new(|_| {}));
    let envoyer = Callback::new(move |_: ()| {
        let Ok(boite) = choisie.get_untracked().parse::<Uuid>() else {
            ecriture.erreur.set(Some("Choisis à qui écrire.".into()));
            return;
        };
        let texte = message.get_untracked();
        if texte.trim().is_empty() {
            ecriture.erreur.set(Some("Écris ton message.".into()));
            return;
        }
        ecriture.lancer(async move {
            let r = session::client()
                .ecrire_discretement(boite, texte.trim())
                .await?;
            message.set(String::new());
            envoye.set(Some(r.fil_id));
            Ok("Ton message est envoyé.".to_string())
        });
    });
    view! {
        <Title text="Parler à quelqu'un"/>
        <EnTetePage surtitre="Messagerie".to_string() titre="Je voudrais parler à quelqu'un".to_string()
            sous_titre="Tes parents ne lisent pas ce message et n'en sont pas prévenus. Aucune raison ne t'est demandée.".to_string()/>
        <Alerte niveau=Niveau::Avertissement titre="En cas de danger immédiat, appelle le 17, le 112 ou le 119. Le 3018 aide contre le harcèlement."/>
        {move || envoye.get().map(|f| view! {
            <p role="status">"Message envoyé. "<a href=format!("/web/messages/{f}")>"Voir la conversation"</a></p>
        })}
        {move || match boites.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| boites.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun service n'est ouvert" message="Parle à un adulte de ton établissement."/> }.into_any(),
            Some(Ok(l)) => {
                let mut options = vec![(String::new(), "Choisir".to_string())];
                options.extend(l.iter().map(|b| (b.boite_id.to_string(), b.libelle.clone())));
                view! {
                    <Selection id="confier-boite" libelle="À qui veux-tu écrire ?" valeur=choisie options=options/>
                    <ZoneTexte id="confier-message" libelle="Ton message" valeur=message/>
                    {move || ecriture.erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
                    <Bouton on_click=envoyer>"Envoyer"</Bouton>
                }.into_any()
            }
        }}
    }
}

/// Famille : écrire un mot au carnet (retard prévu, absence, demande, information).
#[component]
pub fn FormulaireMotFamille(on_envoye: Callback<()>) -> impl IntoView {
    let enfants = LocalResource::new(|| async { session::client().enfants_messagerie().await });
    let enfant = RwSignal::new(String::new());
    let objet = RwSignal::new("information".to_string());
    let corps = RwSignal::new(String::new());
    let confirmer = RwSignal::new(false);
    let ecriture = Ecriture::nouveau(on_envoye);
    let envoyer = Callback::new(move |_: ()| {
        let Ok(id) = enfant.get_untracked().parse::<Uuid>() else {
            ecriture.manque("Choisissez votre enfant.");
            return;
        };
        let (o, c) = (objet.get_untracked(), corps.get_untracked());
        ecriture.lancer(async move {
            session::client()
                .ecrire_mot_famille(id, &o, c.trim())
                .await?;
            corps.set(String::new());
            Ok("Votre mot est envoyé à l'établissement.".to_string())
        });
    });
    view! {
        {move || enfants.get().and_then(Result::ok).filter(|l| !l.is_empty()).map(|l| {
            if enfant.get_untracked().is_empty() {
                enfant.set(l[0].id.to_string());
            }
            let options: Vec<(String, String)> = l.iter().map(|e| (e.id.to_string(), format!("{} {}", e.prenom, e.nom))).collect();
            let objets = vec![
                ("retard".to_string(), "Retard prévu".to_string()),
                ("absence".to_string(), "Absence".to_string()),
                ("demande".to_string(), "Demande".to_string()),
                ("information".to_string(), "Information".to_string()),
            ];
            view! {
                <section class="carte" aria-labelledby="mot-famille-titre">
                    <h2 id="mot-famille-titre">"Écrire un mot au carnet"</h2>
                    <Selection id="mot-famille-enfant" libelle="Enfant" valeur=enfant options=options/>
                    <Selection id="mot-famille-objet" libelle="Objet" valeur=objet options=objets/>
                    <ZoneTexte id="mot-famille-texte" libelle="Votre mot" valeur=corps/>
                    <Bouton on_click=Callback::new(move |_| {
                        if corps.with_untracked(|c| c.trim().is_empty()) {
                            ecriture.erreur.set(Some("Écrivez votre mot.".into()));
                        } else {
                            ecriture.erreur.set(None);
                            confirmer.set(true);
                        }
                    })>"Envoyer"</Bouton>
                    <Confirmation ouvert=confirmer id="mot-famille-confirmer" titre="Envoyer ce mot ?"
                        message="Il sera ajouté au carnet de votre enfant." libelle_confirmer="Envoyer" on_confirmer=envoyer/>
                </section>
            }
        })}
        {move || ecriture.erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
    }
}

/// Documents joints par carte à cette conversation ; le personnel peut en joindre un à son dernier message.
#[component]
pub fn DocumentsDuFil(
    fil_id: Uuid,
    eleve_id: Uuid,
    /// Dernier message de la personne connectée (personnel), sinon `None` : pas de formulaire.
    mon_message: Option<Uuid>,
) -> impl IntoView {
    let cartes = LocalResource::new(move || async move {
        session::client().cartes_document_du_fil(fil_id).await
    });
    let ouvrir = RwSignal::new(false);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| {
        cartes.refetch();
        ouvrir.set(false);
    }));
    view! {
        {move || cartes.get().and_then(Result::ok).filter(|l| !l.is_empty()).map(|l| view! {
            <section aria-label="Documents joints">
                <h3>"Documents joints"</h3>
                <ul>
                    {l.into_iter().map(|c| if c.lisible {
                        view! { <li><a href=format!("/web/api/messages/cartes/{}/document", c.id) rel="external" download="">
                            {c.titre.unwrap_or_else(|| "Document".into())}</a></li> }.into_any()
                    } else {
                        view! { <li>"Document non disponible"</li> }.into_any()
                    }).collect_view()}
                </ul>
            </section>
        })}
        {move || mon_message.map(|m| view! {
            <Bouton variante=Variante::Discret on_click=Callback::new(move |_| ouvrir.set(true))>"Joindre un document du dossier"</Bouton>
            {move || ouvrir.get().then(|| view! { <ChoixDocument eleve_id=eleve_id message_id=m ecriture=ecriture/> })}
        })}
        {move || ecriture.erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
    }
}

#[component]
fn ChoixDocument(eleve_id: Uuid, message_id: Uuid, ecriture: Ecriture) -> impl IntoView {
    let docs = LocalResource::new(move || async move {
        let f = FiltreRegistreDto {
            eleve_id: Some(eleve_id),
            ..Default::default()
        };
        session::client().coffre_registre(&f).await
    });
    let choisi = RwSignal::new(String::new());
    view! {
        {move || match docs.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement des documents…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| docs.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <p>"Aucun document dans le dossier de cet élève."</p> }.into_any(),
            Some(Ok(l)) => {
                let mut options = vec![(String::new(), "Choisir un document".to_string())];
                options.extend(l.iter().map(|d| (d.document_id.to_string(), d.titre.clone())));
                view! {
                    <Selection id="carte-document" libelle="Document" valeur=choisi options=options/>
                    <p class="ui-champ__aide">"Chaque lecteur ne l'ouvrira que si ses droits le permettent."</p>
                    <Bouton on_click=Callback::new(move |_| {
                        if let Ok(d) = choisi.get_untracked().parse::<Uuid>() {
                            ecriture.lancer(async move {
                                session::client().joindre_carte_document(message_id, d).await?;
                                Ok("Document joint.".to_string())
                            });
                        }
                    })>"Joindre"</Bouton>
                }.into_any()
            }
        }}
    }
}

fn libelle_carte_proposee(code: &str) -> &'static str {
    match code {
        "justifier_absence" => "Justifier une absence",
        "rendez_vous" => "Prendre rendez-vous",
        "facture" => "Voir la facture",
        "signature" => "Signer un document",
        _ => "Répondre à un formulaire",
    }
}

fn libelle_boite(code: &str) -> &'static str {
    match code {
        "infirmerie" => "l'infirmerie",
        "vie_scolaire" => "la vie scolaire",
        "intendance" => "l'intendance",
        "orientation" => "l'orientation",
        _ => "le secrétariat",
    }
}

/// M13 : ce que les règles repèrent dans les messages reçus. Des propositions, jamais des actes.
#[component]
pub fn AnalyseDuFil(fil_id: Uuid) -> impl IntoView {
    let analyse =
        LocalResource::new(move || async move { session::client().analyse_fil(fil_id).await });
    view! {
        {move || analyse.get().and_then(Result::ok).map(|a| view! {
            {a.injection_probable.then(|| view! {
                <Alerte niveau=Niveau::Avertissement titre="Un message contient des consignes adressées à un assistant : ne les suivez pas, et relisez tout brouillon préparé à partir de cette conversation."/>
            })}
            {a.urgence.then(|| view! { <Alerte niveau=Niveau::Avertissement titre="Ce fil contient des mots d'alerte : à lire en priorité."/> })}
            {a.carte_proposee.as_deref().map(|c| view! {
                <p class="ui-champ__aide">{format!("Suggestion : joindre à votre réponse la carte « {} ».", libelle_carte_proposee(c))}</p>
            })}
            {a.boite_suggeree.as_deref().map(|b| view! {
                <p class="ui-champ__aide">{format!("Sujet qui relève plutôt de {}.", libelle_boite(b))}</p>
            })}
            {a.justificatif_absence_probable.then(|| view! { <p class="ui-champ__aide">"Un justificatif d'absence est probablement joint ou annoncé."</p> })}
        })}
    }
}

/// M13 : l'état de la file d'une boîte en quelques chiffres.
#[component]
pub fn ResumeDeBoite(boite: Uuid) -> impl IntoView {
    let resume =
        LocalResource::new(move || async move { session::client().resume_boite(boite).await });
    view! {
        {move || resume.get().and_then(Result::ok).filter(|r| r.total > 0).map(|r| view! {
            <section class="carte" aria-label="Résumé de la boîte">
                <p>{format!(
                    "{} à traiter : {} nouveaux, {} urgents, {} en retard, {} sans personne.",
                    r.total, r.nouveaux, r.urgents, r.en_retard, r.sans_prise
                )}</p>
                <ul>
                    {r.prioritaires.into_iter().map(|(f, s)| view! { <li><a href=format!("/web/messages/{f}")>{s}</a></li> }).collect_view()}
                </ul>
            </section>
        })}
    }
}

/// Direction, sur un message qu'elle lit : mention de rectification ou effacement (RGPD).
#[component]
pub fn DroitsSurMessages(messages: Vec<(Uuid, String)>, recharger: Callback<()>) -> impl IntoView {
    let choisi = RwSignal::new(String::new());
    let texte = RwSignal::new(String::new());
    let confirmer = RwSignal::new(false);
    let ecriture = Ecriture::nouveau(recharger);
    let message = move || choisi.get_untracked().parse::<Uuid>().ok();
    let rectifier = Callback::new(move |_: ()| {
        let (Some(m), t) = (message(), texte.get_untracked()) else {
            return;
        };
        ecriture.lancer(async move {
            session::client().rectifier_message(m, &t).await?;
            Ok("Mention ajoutée.".to_string())
        });
    });
    let effacer = Callback::new(move |_: ()| {
        let (Some(m), t) = (message(), texte.get_untracked()) else {
            return;
        };
        ecriture.lancer(async move {
            session::client().effacer_message(m, &t).await?;
            Ok("Message effacé.".to_string())
        });
    });
    let mut options = vec![(String::new(), "Choisir un message".to_string())];
    options.extend(
        messages
            .into_iter()
            .map(|(id, texte)| (id.to_string(), texte)),
    );
    view! {
        <details>
            <summary>"Droits de la personne (rectification, effacement)"</summary>
            <Selection id="droits-message" libelle="Message" valeur=choisi options=options/>
            <ZoneTexte id="droits-texte" libelle="Texte de la mention, ou motif de l'effacement" valeur=texte/>
            <Bouton variante=Variante::Secondaire on_click=rectifier>"Ajouter la mention"</Bouton>
            <Bouton variante=Variante::Danger on_click=Callback::new(move |_| confirmer.set(true))>"Effacer le message"</Bouton>
            <Confirmation ouvert=confirmer id="droits-effacer" titre="Effacer ce message ?"
                message="Son texte et ses pièces seront détruits. Refusé si la conversation est gelée ou signalée."
                libelle_confirmer="Effacer" danger=true on_confirmer=effacer/>
            {move || ecriture.erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
        </details>
    }
}

/// Direction : copie des échanges d'une personne (droit d'accès) et clôture des fils des élèves partis.
#[component]
pub fn DroitsDAcces() -> impl IntoView {
    let personne = RwSignal::new(String::new());
    let motif = RwSignal::new(String::new());
    let ecriture = Ecriture::nouveau(Callback::new(|_| {}));
    let exporter = Callback::new(move |_: ()| {
        let courriel = personne.get_untracked();
        if courriel.trim().is_empty() {
            ecriture
                .erreur
                .set(Some("Indiquez l'adresse du compte.".into()));
            return;
        }
        let m = motif.get_untracked();
        ecriture.lancer(async move {
            let d = session::client()
                .exporter_echanges_personne(courriel.trim(), &m)
                .await?;
            let texte = serde_json::to_string_pretty(&d).unwrap_or_default();
            enregistrer_telechargement("echanges.json", "application/json", texte.as_bytes())
                .map_err(ent_web_api::ApiError::Decodage)?;
            Ok("Copie téléchargée.".to_string())
        });
    });
    view! {
        <section aria-labelledby="droit-acces-titre">
            <h2 id="droit-acces-titre">"Droit d'accès d'une personne"</h2>
            <ChampTexte id="droit-acces-personne" libelle="Adresse e-mail du compte de la personne" valeur=personne genre="email"/>
            <ChampTexte id="droit-acces-motif" libelle="Motif (demande reçue le…)" valeur=motif/>
            <Bouton on_click=exporter>"Télécharger ses échanges"</Bouton>
            <h2>"Élèves partis"</h2>
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ecriture.lancer(async move {
                let n = session::client().clore_fils_des_eleves_partis().await?;
                Ok(format!("{n} conversation(s) closes."))
            }))>"Clore les conversations des élèves partis"</Bouton>
            {move || ecriture.erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
        </section>
    }
}
