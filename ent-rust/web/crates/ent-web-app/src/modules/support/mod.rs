//! `/web/support` (socle 28, MS8) : demander de l'aide à l'équipe ScolIA, et décider seul de l'accès aux données. L'accès est
//! demandé pour quatre heures au plus, en lecture, par domaine ; il se coupe à tout instant et laisse un rapport.

pub mod modele;

use ent_types::support_editeur::*;
use ent_web_ui::{
    Alerte, Badge, Bouton, ChampTexte, EnTetePage, EtatVide, Niveau, Selection, Squelette, Taille,
    TonEtat, Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos_meta::Title;

use crate::noyau::confirmer_passkey::ConfirmerParPasskey;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::{date_heure_paris, date_heure_phrase};

#[component]
pub fn PageSupport() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let donnees = LocalResource::new(move || {
        version.track();
        async { session::client().support().await }
    });
    let recharger = Callback::new(move |_| version.update(|v| *v += 1));
    view! {
        <Title text="Support ScolIA"/>
        <EnTetePage
            surtitre="Aide".to_string()
            titre="Support ScolIA".to_string()
            sous_titre="Posez vos questions à l'équipe. Elle ne voit aucune donnée de l'établissement sans votre accord.".to_string()
        />
        {move || match donnees.get() {
            None => view! { <Squelette lignes=8 libelle="Chargement des demandes…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=recharger/> }.into_any(),
            Some(Ok(v)) => view! { <Contenu vue=v recharger=recharger/> }.into_any(),
        }}
    }
}

#[component]
fn Contenu(vue: SupportVue, recharger: Callback<()>) -> impl IntoView {
    let maintenant = chrono::Utc::now();
    let peut = vue.peut_autoriser;
    // Ce qui attend une décision, puis ce qui est ouvert, restent en tête ; le reste est de l'historique.
    let (actives, passees): (Vec<_>, Vec<_>) = vue
        .autorisations
        .into_iter()
        .partition(|a| a.etat == "demandee" || modele::en_cours(a, maintenant));
    let sans_demande = vue.demandes.is_empty();
    view! {
        {(!actives.is_empty()).then(|| view! {
            <section class="mac-section" aria-labelledby="sup-acces">
                <h2 id="sup-acces">"Accès aux données"</h2>
                {actives.into_iter().map(|a| view! { <Acces a=a peut=peut recharger=recharger/> }).collect_view()}
            </section>
        })}
        <NouvelleDemande recharger=recharger/>
        <section class="mac-section" aria-labelledby="sup-demandes">
            <h2 id="sup-demandes">"Demandes"</h2>
            {sans_demande.then(|| view! { <EtatVide titre="Aucune demande" message="Vos échanges avec l'équipe ScolIA apparaîtront ici."/> })}
            {vue.demandes.into_iter().map(|d| view! { <Demande d=d recharger=recharger/> }).collect_view()}
        </section>
        {peut.then(|| view! {
            <Rapport passees=passees urgences=vue.urgences intervenants=vue.intervenants mois=vue.mois/>
        })}
    }
}

#[component]
fn NouvelleDemande(recharger: Callback<()>) -> impl IntoView {
    let ecriture = Ecriture::nouveau(recharger);
    let categorie = RwSignal::new("panne".to_string());
    let gravite = RwSignal::new("genant".to_string());
    let objet = RwSignal::new(String::new());
    let texte = RwSignal::new(String::new());
    let categories = CATEGORIES
        .iter()
        .map(|(c, l)| ((*c).into(), (*l).into()))
        .collect::<Vec<_>>();
    let gravites = GRAVITES
        .iter()
        .map(|(c, l, _)| ((*c).into(), (*l).into()))
        .collect::<Vec<_>>();
    let envoyer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let b = OuvrirDemande {
            categorie: categorie.get_untracked(),
            gravite: gravite.get_untracked(),
            objet: objet.get_untracked(),
            texte: texte.get_untracked(),
            ecran_code: String::new(),
        };
        if let Some(m) = modele::verifier_demande(&b.objet, &b.texte) {
            ecriture.erreur.set(Some(m.into()));
            return;
        }
        ecriture.lancer_unique(
            "Vérifiez dans la liste si votre demande est partie avant de recommencer.",
            async move {
                let n = session::client().support_ouvrir(&b).await?;
                Ok(format!("Demande n° {n} envoyée."))
            },
        );
    };
    view! {
        <details class="mac-details">
            <summary>"Ouvrir une demande"</summary>
            <form class="mac-formulaire" on:submit=envoyer novalidate>
                <Selection id="sup-categorie" libelle="De quoi s'agit-il ?" valeur=categorie options=categories/>
                <Selection id="sup-gravite" libelle="Est-ce que cela vous arrête ?" valeur=gravite options=gravites/>
                <p class="texte-attenue" role="status">{move || modele::promesse(&gravite.get())}</p>
                <ChampTexte id="sup-objet" libelle="Objet" valeur=objet requis=true/>
                <ZoneTexte id="sup-texte" libelle="Ce qui se passe" valeur=texte requis=true
                    aide="Dites l'écran et ce que vous attendiez. Ne nommez aucun élève : l'équipe demandera un accès si elle en a besoin."/>
                <RetourEcriture ecriture=ecriture/>
                <p><Bouton soumettre=true en_cours=Signal::derive(move || ecriture.en_cours.get())>"Envoyer"</Bouton></p>
            </form>
        </details>
    }
}

#[component]
fn Demande(d: DemandeSupport, recharger: Callback<()>) -> impl IntoView {
    let ecriture = Ecriture::nouveau(recharger);
    let id = d.id;
    let close = d.etat == "close";
    let reponse = RwSignal::new(String::new());
    let champ = format!("sup-rep-{id}");
    let suivi = modele::suivi(&d);
    let ton = modele::ton_demande(&d);
    let detail = format!(
        "{}, {}, ouverte le {} par {}",
        libelle_categorie(&d.categorie),
        libelle_gravite(&d.gravite)
            .split(" :")
            .next()
            .unwrap_or_default()
            .to_lowercase(),
        date_heure_phrase(d.cree_le),
        d.ouverte_par
    );
    let deplie = d.etat == "attente";
    let repondre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let t = reponse.get_untracked().trim().to_string();
        if t.is_empty() {
            ecriture.erreur.set(Some("Écrivez votre message.".into()));
            return;
        }
        ecriture.lancer_unique(
            "Vérifiez si votre message est parti avant de recommencer.",
            async move {
                session::client()
                    .support_ecrire(id, &EcrireDemande { texte: t })
                    .await?;
                Ok("Message envoyé.".to_string())
            },
        );
    };
    let changer = Callback::new(move |_| {
        ecriture.lancer(async move {
            let etat = if close { "ouverte" } else { "close" };
            session::client().support_changer(id, etat).await?;
            Ok(if close {
                "Demande rouverte."
            } else {
                "Demande close."
            }
            .to_string())
        })
    });
    let bouton = if close { "Rouvrir" } else { "Clore la demande" };
    let accessible = format!("{bouton} n° {}", d.numero);
    view! {
        <article class="mac-retour">
            <div class="mac-retour__tete">
                <strong>{format!("N° {} : {}", d.numero, d.objet)}</strong>
                <Badge libelle=libelle_etat_demande(&d.etat) ton=ton/>
            </div>
            <p class="texte-attenue">{detail}</p>
            <p>{suivi}</p>
            <details class="mac-details" open=deplie>
                <summary>{format!("Échanges ({})", d.messages.len())}</summary>
                {d.messages.into_iter().map(|m| {
                    let classe = if m.editeur { "sup-message sup-message--editeur" } else { "sup-message" };
                    let de = if m.editeur { format!("{} (équipe ScolIA)", m.auteur) } else { m.auteur };
                    view! {
                        <div class=classe>
                            <p class="texte-attenue">{format!("{de}, le {}", date_heure_phrase(m.le))}</p>
                            <p class="mac-retour__texte">{m.texte}</p>
                        </div>
                    }
                }).collect_view()}
                {(!close).then(|| view! {
                    <form class="mac-formulaire" on:submit=repondre novalidate>
                        <ZoneTexte id=champ libelle="Votre réponse" valeur=reponse/>
                        <p><Bouton soumettre=true en_cours=Signal::derive(move || ecriture.en_cours.get())>"Répondre"</Bouton></p>
                    </form>
                })}
            </details>
            <RetourEcriture ecriture=ecriture/>
            <Bouton taille=Taille::Compacte variante=Variante::Discret libelle_accessible=accessible on_click=changer>{bouton}</Bouton>
        </article>
    }
}

/// Une demande d'accès : ce que l'équipe verra, puis accorder, refuser ou couper.
#[component]
fn Acces(a: AutorisationSupport, peut: bool, recharger: Callback<()>) -> impl IntoView {
    let ecriture = Ecriture::nouveau(recharger);
    let id = a.id;
    let maintenant = chrono::Utc::now();
    let (etat, ton) = modele::etat_acces(&a, maintenant);
    let ouvert = modele::en_cours(&a, maintenant);
    let decider = peut && a.etat == "demandee";
    let mot = RwSignal::new(String::new());
    let champ = format!("sup-mdp-{id}");
    let portee = modele::portee(&a);
    let envoyer = move |accorder: bool| {
        let m = mot.get_untracked();
        if accorder && m.is_empty() {
            ecriture.erreur.set(Some(
                "Confirmez avec votre mot de passe ou votre clé d'accès.".into(),
            ));
            return;
        }
        let b = DeciderAutorisation {
            accorder,
            mot_de_passe: accorder.then_some(m),
        };
        ecriture.lancer(async move {
            session::client().support_decider(id, &b).await?;
            mot.set(String::new());
            Ok(if accorder {
                "Accès ouvert. Vous pouvez le couper à tout instant."
            } else {
                "Accès refusé."
            }
            .to_string())
        });
    };
    let couper = Callback::new(move |_| {
        ecriture.lancer(async move {
            session::client().support_revoquer(id).await?;
            Ok("Accès coupé.".to_string())
        })
    });
    view! {
        <article class="mac-retour">
            <div class="mac-retour__tete">
                <strong>{format!("{} demande un accès", a.intervenant)}</strong>
                <Badge libelle=etat ton=ton/>
            </div>
            <p class="texte-attenue">{format!("Pour la demande n° {} : {}", a.demande_numero, a.demande_objet)}</p>
            <p class="mac-retour__texte">{a.motif}</p>
            <p><strong>"L'équipe verra : "</strong>{portee}</p>
            {a.fin_le.filter(|_| ouvert).map(|f| view! { <p>{format!("L'accès se ferme seul le {}.", date_heure_phrase(f))}</p> })}
            <ListeConsultations l=a.consultations/>
            <RetourEcriture ecriture=ecriture/>
            {decider.then(|| view! {
                <form class="mac-formulaire" novalidate on:submit=move |ev: leptos::ev::SubmitEvent| { ev.prevent_default(); envoyer(true); }>
                    <ChampTexte id=champ libelle="Votre mot de passe, pour accorder" valeur=mot genre="password" autocomplete="current-password"/>
                    <ConfirmerParPasskey champ=mot/>
                    <p class="mac-liens">
                        <Bouton soumettre=true en_cours=Signal::derive(move || ecriture.en_cours.get())>"Accorder cet accès"</Bouton>
                        <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| envoyer(false))>"Refuser"</Bouton>
                    </p>
                </form>
            })}
            {(peut && ouvert).then(|| view! {
                <Bouton variante=Variante::Danger en_cours=Signal::derive(move || ecriture.en_cours.get()) on_click=couper>"Couper l'accès"</Bouton>
            })}
        </article>
    }
}

#[component]
fn ListeConsultations(l: Vec<ConsultationSupport>) -> impl IntoView {
    (!l.is_empty()).then(|| {
        view! {
            <details class="mac-details">
                <summary>{format!("Ce qui a été ouvert ({})", l.len())}</summary>
                <ul>{l.iter().map(|c| view! { <li>{modele::consultation(c)}</li> }).collect_view()}</ul>
            </details>
        }
    })
}

/// Pour la direction : interventions passées, accès d'urgence, équipe habilitée, compte par mois.
#[component]
fn Rapport(
    passees: Vec<AutorisationSupport>,
    urgences: Vec<UrgenceSupport>,
    intervenants: Vec<IntervenantSupport>,
    mois: Vec<MoisSupport>,
) -> impl IntoView {
    let maintenant = chrono::Utc::now();
    let personne = intervenants.is_empty();
    view! {
        {(!urgences.is_empty()).then(|| view! {
            <section class="mac-section" aria-labelledby="sup-urgences">
                <h2 id="sup-urgences">"Interventions d'urgence"</h2>
                <Alerte niveau=Niveau::Avertissement titre="L'équipe a rétabli les envois ou les files d'attente sans attendre votre accord. Elle n'a vu aucune donnée de personne."/>
                <ul>
                    {urgences.into_iter().map(|u| view! {
                        <li>{format!("{}, {} : {}", date_heure_paris(u.le), u.intervenant, u.motif)}</li>
                    }).collect_view()}
                </ul>
            </section>
        })}
        {(!passees.is_empty()).then(|| view! {
            <section class="mac-section" aria-labelledby="sup-passes">
                <h2 id="sup-passes">"Accès passés"</h2>
                {passees.into_iter().map(|a| {
                    let (etat, ton) = modele::etat_acces(&a, maintenant);
                    let decision = a.decidee_le.map(|d| format!("Décidé le {} par {}.", date_heure_phrase(d), a.decidee_par.clone().unwrap_or_default()));
                    let titre = format!("{}, demande n° {}", a.intervenant, a.demande_numero);
                    let portee = modele::portee(&a);
                    view! {
                        <article class="mac-retour">
                            <div class="mac-retour__tete"><strong>{titre}</strong><Badge libelle=etat ton=ton/></div>
                            <p>{portee}</p>
                            {decision.map(|d| view! { <p class="texte-attenue">{d}</p> })}
                            <ListeConsultations l=a.consultations/>
                        </article>
                    }
                }).collect_view()}
            </section>
        })}
        <section class="mac-section" aria-labelledby="sup-equipe">
            <h2 id="sup-equipe">"Qui peut intervenir"</h2>
            {personne.then(|| view! { <p class="texte-attenue">"Personne n'est habilité pour l'instant."</p> })}
            <ul class="ui-liste">
                {intervenants.into_iter().map(|i| {
                    let fonction = if i.fonction == "operateur" { "Exploitation" } else { "Support" };
                    view! {
                        <li class="ui-ligne">
                            <span>{i.nom}" "<Badge libelle=fonction ton=TonEtat::Neutre/></span>
                            <span class="texte-attenue">{format!("Engagement de confidentialité signé le {}", i.confidentialite_le.format("%d/%m/%Y"))}</span>
                        </li>
                    }
                }).collect_view()}
            </ul>
        </section>
        {(!mois.is_empty()).then(|| view! {
            <section class="mac-section" aria-labelledby="sup-mois">
                <h2 id="sup-mois">"Mois par mois"</h2>
                <table class="ui-tableau ui-tableau--cartes">
                    <caption class="ui-sr">"Activité du support, mois par mois"</caption>
                    <thead><tr>
                        <th scope="col">"Mois"</th><th scope="col">"Demandes"</th><th scope="col">"Accès décidés"</th>
                        <th scope="col">"Consultations"</th><th scope="col">"Urgences"</th>
                    </tr></thead>
                    <tbody>
                        {mois.into_iter().map(|m| view! {
                            <tr>
                                <th scope="row">{modele::mois(m.mois)}</th>
                                <td data-label="Demandes">{m.demandes}</td>
                                <td data-label="Accès décidés">{m.autorisations}</td>
                                <td data-label="Consultations">{m.consultations}</td>
                                <td data-label="Urgences">{m.urgences}</td>
                            </tr>
                        }).collect_view()}
                    </tbody>
                </table>
            </section>
        })}
    }
}
