//! Annuaire du personnel et fiche d'organisation d'un agent (socle 6, lots P1 et P11a, PRS-01 à PRS-08) :
//! `/web/personnels/annuaire` et `/web/personnels/agents/:id`. L'annuaire est ouvert à tout le personnel ; la fiche
//! exige `personnels.lire`. Le serveur reste l'autorité : pas de téléphone, contacts d'urgence et motif d'identité
//! restreinte rendus seulement aux droits concernés, l'écran affiche ce qu'il reçoit.

mod gestion;
pub mod modele;

use ent_types::personnels::{AgentResumeDto, FicheAgentDto};
use ent_web_ui::{
    AccesRefuse, Alerte, Badge, Bouton, ChampTexte, EnTetePage, EtatVide, LienBouton, Niveau,
    Selection, Squelette, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use leptos_router::hooks::use_params_map;
use uuid::Uuid;

use crate::composants_metier::confirmation_detaillee::ConfirmationDetaillee;
use crate::noyau::coquille::{use_droits, use_droits_moteur};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::aujourdhui;
use gestion::{
    AccesCompte, AjouterALaFiche, GesteEngagement, IdentiteRestreinte, ModifierIdentite,
    NouvelEngagement, Secours, TerminerLigne,
};
use modele::{
    engagement_en_cours, etats_du_filtre, libelle_alerte, libelle_etat, libelle_etat_invitation,
    libelle_motif_fin, libelle_systeme, options_filtres, options_profils, periode, peut_annuler,
    peut_inviter_par_email, peut_relancer, phrase_engagement, phrase_invitation,
    phrase_qualification, sous_titre, ton_etat, ton_etat_invitation,
};

#[component]
pub fn PageAnnuaire() -> impl IntoView {
    let droits = use_droits();
    let ctx = session::use_session();
    view! {
        <Title text="Annuaire du personnel"/>
        <EnTetePage
            surtitre="Personnels".to_string()
            titre="Annuaire du personnel".to_string()
            sous_titre="Retrouver un collègue, sa fonction et son adresse.".to_string()
        />
        {move || match ctx.moi.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ctx.moi.refetch())/> }.into_any(),
            Some(Ok(_)) if !droits.get().personnel => {
                view! { <AccesRefuse message="L'annuaire est réservé au personnel de l'établissement."/> }.into_any()
            }
            Some(Ok(_)) => view! { <Annuaire/> }.into_any(),
        }}
    }
}

#[component]
fn Annuaire() -> impl IntoView {
    let moteur = use_droits_moteur();
    let saisie = RwSignal::new(String::new());
    let filtre = RwSignal::new("actifs".to_string());
    // La recherche part au clic ou à Entrée, jamais à chaque frappe.
    let demande = RwSignal::new((String::new(), "actifs".to_string()));
    let liste = LocalResource::new(move || {
        let (q, f) = demande.get();
        async move {
            session::client()
                .annuaire_personnel(&q, etats_du_filtre(&f))
                .await
        }
    });
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        demande.set((saisie.get_untracked(), filtre.get_untracked()));
    };
    view! {
        <form class="anp-recherche" role="search" on:submit=soumettre>
            <ChampTexte id="anp-q" libelle="Nom ou fonction" genre="search" valeur=saisie/>
            <Selection id="anp-etat" libelle="Afficher" valeur=filtre options=options_filtres()/>
            <Bouton variante=Variante::Primaire soumettre=true>"Rechercher"</Bouton>
        </form>
        {move || moteur.get().peut_gerer_personnels().then(|| view! {
            <div class="anp-actions">
                <LienBouton href="/web/personnels/arrivee".to_string() variante=Variante::Secondaire>"Accueillir un nouvel agent"</LienBouton>
                <LienBouton href="/web/personnels/import".to_string() variante=Variante::Secondaire>"Importer une liste"</LienBouton>
                <a class="ui-btn ui-btn--secondaire" href="/web/api/personnels/exports/agents" download="personnels.csv">"Télécharger la liste"</a>
            </div>
        })}
        {move || match liste.get() {
            None => view! { <Squelette lignes=5 libelle="Chargement de l'annuaire…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => {
                view! { <EtatVide titre="Aucun agent" message="Aucun agent ne correspond à la recherche."/> }.into_any()
            }
            Some(Ok(l)) => {
                let avec_fiche = moteur.get().peut_lire_personnels();
                view! {
                    <p class="texte-attenue" role="status">{format!("{} agent(s)", l.len())}</p>
                    <ul class="anp-liste">
                        {l.into_iter().map(|a| view! { <LigneAgent agent=a avec_fiche=avec_fiche/> }).collect_view()}
                    </ul>
                }.into_any()
            }
        }}
    }
}

#[component]
fn LigneAgent(agent: AgentResumeDto, avec_fiche: bool) -> impl IntoView {
    let fonction = sous_titre(&agent);
    let nom = agent.nom_affiche.clone();
    let fiche = format!("/web/personnels/agents/{}", agent.agent_id);
    view! {
        <li class="anp-ligne">
            <div class="anp-ligne__identite">
                {if avec_fiche {
                    view! { <a href=fiche class="anp-nom">{nom}</a> }.into_any()
                } else {
                    view! { <strong class="anp-nom">{nom}</strong> }.into_any()
                }}
                <span class="texte-attenue">{fonction}</span>
            </div>
            <Badge libelle=libelle_etat(&agent.etat) ton=ton_etat(&agent.etat)/>
            {agent.email.clone().map(|m| view! {
                <a class="anp-email" href=format!("mailto:{m}")>{m.clone()}</a>
            })}
            {agent.identite_restreinte.then(|| view! {
                <Badge libelle="Identité restreinte" ton=ent_web_ui::TonEtat::Info/>
            })}
        </li>
    }
}

#[component]
pub fn PageFicheAgent() -> impl IntoView {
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
        <Title text="Fiche d'un agent"/>
        <EnTetePage
            surtitre="Personnels".to_string()
            titre="Fiche d'un agent".to_string()
            sous_titre="Organisation : engagements, fonctions, disciplines, qualifications.".to_string()
        />
        {move || match ctx.moi.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ctx.moi.refetch())/> }.into_any(),
            Some(Ok(_)) if !droits.get().personnel => {
                view! { <AccesRefuse message="Cette page est réservée au personnel de l'établissement."/> }.into_any()
            }
            Some(Ok(_)) if !moteur.get().peut_lire_personnels() => {
                view! { <AccesRefuse message="La fiche d'organisation est réservée à la direction et au secrétariat."/> }.into_any()
            }
            Some(Ok(_)) => match agent() {
                Some(id) => view! { <Fiche agent=id/> }.into_any(),
                None => view! { <EtatVide titre="Agent introuvable" message="L'adresse ne désigne aucun agent."/> }.into_any(),
            },
        }}
    }
}

#[component]
fn Fiche(agent: Uuid) -> impl IntoView {
    let fiche =
        LocalResource::new(move || async move { session::client().fiche_agent(agent).await });
    // Au-dessus de la fiche : le retour d'une écriture survit à son rechargement.
    let ecriture = Ecriture::nouveau(Callback::new(move |_| fiche.refetch()));
    view! {
        <RetourEcriture ecriture=ecriture/>
        {move || match fiche.get() {
            None => view! { <Squelette lignes=6 libelle="Chargement de la fiche…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| fiche.refetch())/> }.into_any(),
            Some(Ok(f)) => view! { <CorpsFiche fiche=f ecriture=ecriture/> }.into_any(),
        }}
    }
}

#[component]
fn CorpsFiche(fiche: FicheAgentDto, ecriture: Ecriture) -> impl IntoView {
    let moteur = use_droits_moteur();
    let gere = Memo::new(move |_| moteur.get().peut_gerer_personnels());
    let protege = Memo::new(move |_| moteur.get().peut_proteger_identite());
    let restreinte = fiche.identite_restreinte;
    let mineur = fiche.personnel_mineur;
    let identite = fiche.identite.clone();
    let pour_ajout = fiche.clone();
    let compte = fiche.acces.clone();
    let nom_compte = match &fiche.identite.prenom {
        Some(p) => format!("{p} {}", fiche.identite.nom),
        None => fiche.identite.nom.clone(),
    };
    let jour = aujourdhui();
    let nom = match &fiche.identite.prenom {
        Some(p) => format!("{p} {}", fiche.identite.nom),
        None => fiche.identite.nom.clone(),
    };
    let id = fiche.agent_id;
    let email_fiche = fiche.identite.email.clone();
    let nom_acces = nom.clone();
    let depart = format!("/web/personnels/agents/{id}/depart");
    let arrivee = format!("/web/personnels/agents/{id}/dossier-arrivee");
    view! {
        <section class="anp-section" aria-labelledby="anp-identite">
            <h2 id="anp-identite" class="vs-section-titre">{nom}</h2>
            <p>
                <Badge libelle=libelle_etat(&fiche.etat) ton=ton_etat(&fiche.etat)/>
                {fiche.identite_restreinte.then(|| view! { <Badge libelle="Identité restreinte" ton=ent_web_ui::TonEtat::Info/> })}
                {fiche.personnel_mineur.then(|| view! { <Badge libelle="Personnel mineur" ton=ent_web_ui::TonEtat::Avertissement/> })}
            </p>
            {fiche.identite.email.clone().map(|m| view! { <p><a href=format!("mailto:{m}")>{m.clone()}</a></p> })}
            {fiche.matricule_interne.clone().map(|m| view! { <p class="texte-attenue">{format!("Matricule interne : {m}")}</p> })}
            {fiche.identite_restreinte_motif.clone().map(|m| view! { <p class="texte-attenue">{format!("Motif de l'identité restreinte : {m}")}</p> })}
            {move || moteur.get().peut_gerer_personnels().then(|| {
                let (depart, arrivee) = (depart.clone(), arrivee.clone());
                view! { <div class="anp-actions"><LienBouton href=arrivee variante=Variante::Secondaire>"Dossier d'arrivée"</LienBouton><LienBouton href=depart variante=Variante::Secondaire>"Planifier un départ"</LienBouton></div> }
            })}
            {move || gere.get().then(|| view! {
                <ModifierIdentite agent=id identite=identite.clone() mineur=mineur ecriture=ecriture/>
            })}
            {move || protege.get().then(|| view! {
                <IdentiteRestreinte agent=id restreinte=restreinte ecriture=ecriture/>
            })}
        </section>
        {compte.map(|a| view! {
            <section class="anp-section" aria-labelledby="anp-compte">
                <h2 id="anp-compte" class="vs-section-titre">"Compte"</h2>
                <Secours user=a.user_id passkeys=a.passkeys gerable=a.gerable/>
                <AccesCompte acces=a nom=nom_compte ecriture=ecriture/>
            </section>
        })}
        {move || moteur.get().peut_gerer_personnels().then(|| view! {
            <Acces agent=id email=email_fiche.clone() nom=nom_acces.clone()/>
        })}
        <section class="anp-section" aria-labelledby="anp-engagements">
            <h2 id="anp-engagements" class="vs-section-titre">"Engagements"</h2>
            {if fiche.engagements.is_empty() {
                view! { <EtatVide titre="Aucun engagement" message="Aucun engagement n'est enregistré pour cet agent."/> }.into_any()
            } else {
                view! {
                    <ul class="anp-liste">
                        {fiche.engagements.iter().map(|e| {
                            let en_cours = engagement_en_cours(e, jour);
                            let pour_geste = e.clone();
                            view! {
                                <li class="anp-ligne">
                                    <span>{phrase_engagement(e)}</span>
                                    {en_cours.then(|| view! { <Badge libelle="En cours" ton=ent_web_ui::TonEtat::Ok/> })}
                                    {e.suspendu.then(|| view! { <Badge libelle="Suspendu" ton=ent_web_ui::TonEtat::Avertissement/> })}
                                    {e.motif_fin.clone().map(|m| view! { <span class="texte-attenue">{libelle_motif_fin(&m)}</span> })}
                                    {e.alertes.iter().map(|a| view! { <Badge libelle=libelle_alerte(a) ton=ent_web_ui::TonEtat::Avertissement/> }).collect_view()}
                                    {move || gere.get().then(|| view! {
                                        <GesteEngagement engagement=pour_geste.clone() ecriture=ecriture/>
                                    })}
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any()
            }}
            {move || gere.get().then(|| view! { <NouvelEngagement agent=id ecriture=ecriture/> })}
        </section>
        <section class="anp-section" aria-labelledby="anp-fonctions">
            <h2 id="anp-fonctions" class="vs-section-titre">"Fonctions et disciplines"</h2>
            <ul class="anp-liste">
                {fiche.fonctions.iter().map(|f| { let (l, l_id, fini) = (f.libelle.clone(), f.id, f.au.is_some()); view! {
                    <li class="anp-ligne">
                        <strong>{f.libelle.clone()}</strong>
                        {f.principale.then(|| view! { <Badge libelle="Principale" ton=ent_web_ui::TonEtat::Info/> })}
                        <span class="texte-attenue">{periode(f.du, f.au)}</span>
                        {move || (gere.get() && !fini).then(|| view! { <TerminerLigne element="fonctions-agent" id=l_id libelle=l.clone() ecriture=ecriture/> })}
                    </li>
                }}).collect_view()}
                {fiche.disciplines.iter().map(|d| { let (l_id, fini) = (d.id, d.au.is_some()); view! {
                    <li class="anp-ligne">
                        <strong>{d.matiere_libelle.clone().or_else(|| d.code_discipline_poste.clone()).unwrap_or_else(|| "Discipline".to_string())}</strong>
                        {d.principale.then(|| view! { <Badge libelle="Principale" ton=ent_web_ui::TonEtat::Info/> })}
                        <span class="texte-attenue">{periode(d.du, d.au)}</span>
                        {move || (gere.get() && !fini).then(|| view! { <TerminerLigne element="disciplines-agent" id=l_id libelle="discipline".to_string() ecriture=ecriture/> })}
                    </li>
                }}).collect_view()}
            </ul>
            {move || gere.get().then(|| view! { <AjouterALaFiche fiche=pour_ajout.clone() ecriture=ecriture/> })}
        </section>
        <section class="anp-section" aria-labelledby="anp-qualifications">
            <h2 id="anp-qualifications" class="vs-section-titre">"Qualifications"</h2>
            {if fiche.qualifications.is_empty() {
                view! { <EtatVide titre="Aucune qualification" message="Aucune qualification n'est enregistrée."/> }.into_any()
            } else {
                view! {
                    <ul class="anp-liste">
                        {fiche.qualifications.iter().map(|q| view! {
                            <li class="anp-ligne">
                                <span>{phrase_qualification(q)}</span>
                                {q.expiree.then(|| view! { <Badge libelle="Expirée" ton=ent_web_ui::TonEtat::Avertissement/> })}
                            </li>
                        }).collect_view()}
                    </ul>
                }.into_any()
            }}
        </section>
        {(!fiche.identifiants.is_empty()).then(|| view! {
            <section class="anp-section" aria-labelledby="anp-identifiants">
                <h2 id="anp-identifiants" class="vs-section-titre">"Identifiants"</h2>
                <ul class="anp-liste">
                    {fiche.identifiants.iter().map(|i| view! {
                        <li class="anp-ligne">
                            <strong>{libelle_systeme(&i.systeme)}</strong>
                            <span>{i.valeur.clone()}</span>
                        </li>
                    }).collect_view()}
                </ul>
            </section>
        })}
        {fiche.contacts_urgence.as_ref().map(|c| view! {
            <section class="anp-section" aria-labelledby="anp-urgence">
                <h2 id="anp-urgence" class="vs-section-titre">"Contacts d'urgence"</h2>
                <p class="texte-attenue">{format!("{} contact(s) déclaré(s) par l'agent.", c.len())}</p>
            </section>
        })}
    }
}

/// Accès au compte (PRS-20, PRS-21) : invitations de l'agent, envoi par e-mail, relance, annulation. Le lien du
/// canal QR ne s'affiche qu'au guichet et n'est pas proposé ici. Le serveur juge la hiérarchie des profils.
#[component]
fn Acces(agent: Uuid, email: Option<String>, nom: String) -> impl IntoView {
    let version = RwSignal::new(0u32);
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().invitations_agent(agent).await }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let profil = RwSignal::new("prof".to_string());
    let confirmer = RwSignal::new(false);
    let adresse_connue = peut_inviter_par_email(email.as_deref());
    let message = format!("Envoyer une invitation à {nom} ? Un lien personnel valable 7 jours est envoyé à l'adresse de la fiche.");
    let envoyer = Callback::new(move |_| {
        let p = profil.get_untracked();
        ecriture.lancer(async move {
            session::client().inviter_agent_par_email(agent, &p).await?;
            Ok("Invitation envoyée.".to_string())
        });
    });
    view! {
        <RetourEcriture ecriture=ecriture/>
        <section class="anp-section" aria-labelledby="anp-acces">
            <h2 id="anp-acces" class="vs-section-titre">"Invitations"</h2>
            {(!adresse_connue).then(|| view! {
                <Alerte niveau=Niveau::Avertissement titre="Aucune adresse e-mail sur la fiche : renseignez-la avant d'inviter par e-mail."/>
            })}
            <div class="anp-recherche">
                <Selection id="anp-profil" libelle="Profil de l'accès" valeur=profil options=options_profils()/>
                <Bouton
                    variante=Variante::Primaire
                    desactive=!adresse_connue
                    en_cours=ecriture.en_cours
                    on_click=Callback::new(move |_| confirmer.set(true))
                >
                    "Inviter par e-mail"
                </Bouton>
            </div>
            {move || match liste.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des invitations…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => {
                    view! { <EtatVide titre="Aucune invitation" message="Aucune invitation n'a été émise pour cet agent."/> }.into_any()
                }
                Some(Ok(l)) => view! {
                    <ul class="anp-liste">
                        {l.into_iter().map(|i| {
                            let id = i.id;
                            let annuler = peut_annuler(&i);
                            let relancer = peut_relancer(&i);
                            view! {
                                <li class="anp-ligne">
                                    <span>{phrase_invitation(&i)}</span>
                                    <Badge libelle=libelle_etat_invitation(&i.etat) ton=ton_etat_invitation(&i.etat)/>
                                    {i.rattachement_identite_existante.then(|| view! { <Badge libelle="Identité existante rattachée" ton=ent_web_ui::TonEtat::Info/> })}
                                    {relancer.then(|| view! {
                                        <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                            ecriture.lancer(async move {
                                                session::client().relancer_invitation(id).await?;
                                                Ok("Invitation relancée.".to_string())
                                            });
                                        })>"Relancer"</Bouton>
                                    })}
                                    {annuler.then(|| view! {
                                        <Bouton variante=Variante::Discret en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                            ecriture.lancer(async move {
                                                session::client().annuler_invitation(id).await?;
                                                Ok("Invitation annulée.".to_string())
                                            });
                                        })>"Annuler"</Bouton>
                                    })}
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
        <ConfirmationDetaillee
            ouvert=confirmer
            id="anp-inviter"
            titre="Inviter par e-mail"
            message=Signal::derive(move || message.clone())
            libelle_confirmer="Envoyer l'invitation"
            on_confirmer=envoyer
        />
    }
}
