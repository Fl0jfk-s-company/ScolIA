//! Arrivée guidée d'un agent (socle 6, lot P11b, PRS-28) : `/web/personnels/arrivee`. Réservée à qui détient
//! `personnels.gerer`. L'assistant recueille la personne, l'engagement, la fonction et l'accès, montre un
//! récapitulatif, puis enchaîne les écritures existantes du serveur (agent, engagement, fonction, invitation par
//! e-mail). Le serveur reste l'autorité : correspondances de personnes, dates, nature, hiérarchie des profils.
//! L'exécution reprend là où elle s'est arrêtée (rien n'est recréé) ; services et missions se poursuivent depuis
//! la fiche et leurs écrans.

pub mod modele;

use ent_web_ui::{
    use_notifications, AccesRefuse, Alerte, Badge, Bouton, Case, ChampTexte, EnTetePage,
    LienBouton, Niveau, Selection, Squelette, Variante,
};
use leptos::prelude::*;
use leptos::task::spawn_local;
use leptos_meta::Title;
use uuid::Uuid;

use crate::modules::personnels_annuaire::modele::options_profils;
use crate::noyau::coquille::{use_droits, use_droits_moteur};
use crate::noyau::ecriture::message_echec;
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::navigation::{MISSIONS_PERSONNEL, REPARTITION_PERSONNEL};
use crate::noyau::session;
use ent_web_api::ResultatCreationAgent;
use modele::{
    actions_restantes, corps_creation, corps_engagement, corps_fonction, etape_modifiable,
    libelle_avertissement, lignes_recapitulatif, nature_limitee, options_employeurs,
    options_fonctions, options_motifs_arrivee, options_natures, peut_inviter,
    phrase_correspondance, profil_propose, valider_engagement, valider_personne, valider_referent,
    Action, Avancement, ChoixPersonne, Etape, SaisieEngagement, SaisiePersonne, ETAPES,
};

#[component]
pub fn PageArriveeAgent() -> impl IntoView {
    let droits = use_droits();
    let moteur = use_droits_moteur();
    let ctx = session::use_session();
    view! {
        <Title text="Arrivée d'un agent"/>
        <EnTetePage
            surtitre="Personnels".to_string()
            titre="Arrivée d'un agent".to_string()
            sous_titre="La personne, son engagement, sa fonction et son accès, en quelques minutes.".to_string()
        />
        {move || match ctx.moi.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ctx.moi.refetch())/> }.into_any(),
            Some(Ok(_)) if !droits.get().personnel => {
                view! { <AccesRefuse message="Cette page est réservée au personnel de l'établissement."/> }.into_any()
            }
            Some(Ok(_)) if !moteur.get().peut_gerer_personnels() => {
                view! { <AccesRefuse message="L'arrivée d'un agent est réservée à la gestion des personnels."/> }.into_any()
            }
            Some(Ok(_)) => view! { <Assistant/> }.into_any(),
        }}
    }
}

/// État partagé des étapes (tous les champs sont des signaux : les étapes se remontent sans perdre la saisie).
#[derive(Clone, Copy)]
struct Etat {
    etape: RwSignal<Etape>,
    nom: RwSignal<String>,
    prenom: RwSignal<String>,
    email: RwSignal<String>,
    nature: RwSignal<String>,
    employeur: RwSignal<String>,
    du: RwSignal<String>,
    au: RwSignal<String>,
    quotite: RwSignal<String>,
    motif: RwSignal<String>,
    referent: RwSignal<String>,
    fonction: RwSignal<String>,
    inviter: RwSignal<bool>,
    profil: RwSignal<String>,
    choix: RwSignal<ChoixPersonne>,
    correspondances: RwSignal<Vec<ent_types::personnels::CorrespondanceAgentDto>>,
    avancement: RwSignal<Avancement>,
    avertissements: RwSignal<Vec<String>>,
    en_cours: RwSignal<bool>,
    erreur: RwSignal<Option<String>>,
}

impl Etat {
    fn nouveau() -> Self {
        let e = SaisieEngagement::default();
        Self {
            etape: RwSignal::new(Etape::Personne),
            nom: RwSignal::new(String::new()),
            prenom: RwSignal::new(String::new()),
            email: RwSignal::new(String::new()),
            nature: RwSignal::new(e.nature),
            employeur: RwSignal::new(e.employeur),
            du: RwSignal::new(e.du),
            au: RwSignal::new(e.au),
            quotite: RwSignal::new(e.quotite),
            motif: RwSignal::new(e.motif),
            referent: RwSignal::new(e.referent),
            fonction: RwSignal::new(String::new()),
            inviter: RwSignal::new(false),
            profil: RwSignal::new("prof".to_string()),
            choix: RwSignal::new(ChoixPersonne::Aucun),
            correspondances: RwSignal::new(Vec::new()),
            avancement: RwSignal::new(Avancement::default()),
            avertissements: RwSignal::new(Vec::new()),
            en_cours: RwSignal::new(false),
            erreur: RwSignal::new(None),
        }
    }

    fn personne(&self) -> SaisiePersonne {
        SaisiePersonne {
            nom: self.nom.get_untracked(),
            prenom: self.prenom.get_untracked(),
            email: self.email.get_untracked(),
        }
    }

    fn engagement(&self) -> SaisieEngagement {
        SaisieEngagement {
            nature: self.nature.get_untracked(),
            employeur: self.employeur.get_untracked(),
            du: self.du.get_untracked(),
            au: self.au.get_untracked(),
            quotite: self.quotite.get_untracked(),
            motif: self.motif.get_untracked(),
            referent: self.referent.get_untracked(),
        }
    }

    /// Des écritures ont déjà eu lieu : l'assistant ne laisse plus modifier la saisie.
    fn commence(&self) -> bool {
        self.avancement.get().agent.is_some()
    }
}

#[component]
fn Assistant() -> impl IntoView {
    let etat = Etat::nouveau();
    let catalogue =
        LocalResource::new(move || async move { session::client().fonctions_catalogue().await });
    view! {
        <nav aria-label="Étapes de l'arrivée">
            <ol class="arv-etapes">
                {ETAPES.iter().map(|e| {
                    let e = *e;
                    view! {
                        <li
                            class="arv-etape"
                            aria-current=move || (etat.etape.get() == e).then_some("step")
                        >
                            <span class="arv-etape__numero">{e.numero()}</span>
                            <span>{e.titre()}</span>
                        </li>
                    }
                }).collect_view()}
            </ol>
        </nav>
        {move || etat.erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
        {move || match catalogue.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement des fonctions…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| catalogue.refetch())/> }.into_any(),
            Some(Ok(cat)) => {
                let cat = StoredValue::new(cat);
                view! { <Contenu etat=etat catalogue=cat/> }.into_any()
            }
        }}
    }
}

#[component]
fn Contenu(
    etat: Etat,
    catalogue: StoredValue<Vec<ent_types::personnels::FonctionCatalogueDto>>,
) -> impl IntoView {
    view! {
        {move || {
            let a = etat.avancement.get();
            let fini = actions_restantes(&a, !etat.fonction.get_untracked().is_empty(), etat.inviter.get_untracked()).is_empty();
            if a.agent.is_some() && fini {
                view! { <Termine etat=etat/> }.into_any()
            } else {
                // Après la création, seules les étapes pas encore écrites se rouvrent.
                let mut etape = etat.etape.get();
                if !etape_modifiable(etape, &a) {
                    etape = Etape::Recapitulatif;
                }
                match etape {
                    Etape::Personne => view! { <EtapePersonne etat=etat/> }.into_any(),
                    Etape::Engagement => view! { <EtapeEngagement etat=etat/> }.into_any(),
                    Etape::Fonction => view! { <EtapeFonction etat=etat catalogue=catalogue/> }.into_any(),
                    Etape::Acces => view! { <EtapeAcces etat=etat catalogue=catalogue/> }.into_any(),
                    Etape::Recapitulatif => view! { <Recapitulatif etat=etat catalogue=catalogue/> }.into_any(),
                }
            }
        }}
    }
}

/// Boutons Précédent / Suivant d'une étape.
#[component]
fn Navigation(etat: Etat, #[prop(default = "Continuer")] suivant: &'static str) -> impl IntoView {
    view! {
        <div class="arv-actions">
            {move || etat.etape.get().precedente().filter(|p| etape_modifiable(*p, &etat.avancement.get())).map(|p| view! {
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
                    etat.erreur.set(None);
                    etat.etape.set(p);
                })>"Précédent"</Bouton>
            })}
            <Bouton variante=Variante::Primaire soumettre=true>{suivant}</Bouton>
        </div>
    }
}

#[component]
fn EtapePersonne(etat: Etat) -> impl IntoView {
    let erreur_nom = RwSignal::new(None::<String>);
    let erreur_email = RwSignal::new(None::<String>);
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let (n, m) = valider_personne(&etat.personne());
        erreur_nom.set(n.clone());
        erreur_email.set(m.clone());
        if n.is_none() && m.is_none() {
            etat.erreur.set(None);
            etat.etape.set(Etape::Engagement);
        }
    };
    // Une saisie modifiée invalide les correspondances déjà montrées et le choix fait sur elles.
    Effect::new(move |precedent: Option<(String, String, String)>| {
        let courant = (etat.nom.get(), etat.prenom.get(), etat.email.get());
        if precedent.is_some_and(|p| p != courant) {
            etat.correspondances.set(Vec::new());
            etat.choix.set(ChoixPersonne::Aucun);
        }
        courant
    });
    view! {
        <section class="arv-section" aria-labelledby="arv-personne">
            <h2 id="arv-personne" class="vs-section-titre">"La personne"</h2>
            <form class="arv-formulaire" on:submit=soumettre novalidate=true>
                <ChampTexte id="arv-nom" libelle="Nom de famille" valeur=etat.nom requis=true erreur=erreur_nom autocomplete="off"/>
                <ChampTexte id="arv-prenom" libelle="Prénom" valeur=etat.prenom autocomplete="off"/>
                <ChampTexte
                    id="arv-email"
                    libelle="Adresse e-mail"
                    genre="email"
                    valeur=etat.email
                    erreur=erreur_email
                    aide="Facultative ; nécessaire pour envoyer l'invitation. Le serveur cherche si cette personne est déjà connue."
                    autocomplete="off"
                />
                <Navigation etat=etat/>
            </form>
            <Correspondances etat=etat/>
        </section>
    }
}

#[component]
fn EtapeEngagement(etat: Etat) -> impl IntoView {
    let erreur_du = RwSignal::new(None::<String>);
    let erreur_au = RwSignal::new(None::<String>);
    let erreur_quotite = RwSignal::new(None::<String>);
    let erreur_referent = RwSignal::new(None::<String>);
    let agents =
        LocalResource::new(|| async { session::client().annuaire_personnel("", "actif").await });
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let (d, a, q) = valider_engagement(&etat.engagement());
        erreur_du.set(d.clone());
        erreur_au.set(a.clone());
        erreur_quotite.set(q.clone());
        let r = valider_referent(&etat.engagement());
        erreur_referent.set(r.clone());
        if d.is_none() && a.is_none() && q.is_none() && r.is_none() {
            etat.etape.set(Etape::Fonction);
        }
    };
    view! {
        <section class="arv-section" aria-labelledby="arv-engagement">
            <h2 id="arv-engagement" class="vs-section-titre">"L'engagement"</h2>
            <form class="arv-formulaire" on:submit=soumettre novalidate=true>
                <Selection id="arv-nature" libelle="Nature de l'engagement" valeur=etat.nature options=options_natures() requis=true/>
                {move || nature_limitee(&etat.nature.get()).then(|| view! {
                    <Alerte niveau=Niveau::Info titre="Cette nature est limitée dans le temps : une date de fin (un an au plus) et un référent sont exigés."/>
                    {move || match agents.get() {
                        None => view! { <Squelette lignes=1 libelle="Chargement des référents possibles…"/> }.into_any(),
                        Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| agents.refetch())/> }.into_any(),
                        Some(Ok(l)) => view! {
                            <Selection id="arv-referent" libelle="Référent" valeur=etat.referent requis=true
                                options=std::iter::once((String::new(), "— Choisir un référent —".to_string()))
                                    .chain(l.into_iter().map(|x| (
                                        x.agent_id.to_string(),
                                        x.nom_affiche,
                                    )))
                                    .collect()/>
                        }.into_any(),
                    }}
                    {move || erreur_referent.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
                })}
                <Selection id="arv-employeur" libelle="Employeur" valeur=etat.employeur options=options_employeurs() requis=true/>
                <ChampTexte id="arv-du" libelle="Premier jour" genre="date" valeur=etat.du requis=true erreur=erreur_du aide="Peut être dans le futur : l'accès s'ouvre ce jour-là."/>
                <ChampTexte id="arv-au" libelle="Dernier jour prévu" genre="date" valeur=etat.au erreur=erreur_au aide="Laisser vide si l'engagement n'a pas de fin."/>
                <ChampTexte id="arv-quotite" libelle="Quotité (%)" genre="text" inputmode="decimal" valeur=etat.quotite erreur=erreur_quotite aide="Facultative : 100 pour un temps plein."/>
                <Selection id="arv-motif" libelle="Motif d'arrivée" valeur=etat.motif options=options_motifs_arrivee()/>
                <Navigation etat=etat/>
            </form>
        </section>
    }
}

#[component]
fn EtapeFonction(
    etat: Etat,
    catalogue: StoredValue<Vec<ent_types::personnels::FonctionCatalogueDto>>,
) -> impl IntoView {
    let options = catalogue.with_value(|c| options_fonctions(c));
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let code = etat.fonction.get_untracked();
        if !code.is_empty() {
            etat.profil
                .set(catalogue.with_value(|c| profil_propose(c, &code)));
        }
        etat.etape.set(Etape::Acces);
    };
    view! {
        <section class="arv-section" aria-labelledby="arv-fonction">
            <h2 id="arv-fonction" class="vs-section-titre">"La fonction"</h2>
            <form class="arv-formulaire" on:submit=soumettre novalidate=true>
                <Selection
                    id="arv-fonction-code"
                    libelle="Fonction principale"
                    valeur=etat.fonction
                    options=options
                    aide="Elle propose le profil d'accès ; rien n'est accordé sans votre confirmation. Les disciplines se renseignent depuis la fiche."
                />
                <Navigation etat=etat/>
            </form>
        </section>
    }
}

#[component]
fn EtapeAcces(
    etat: Etat,
    catalogue: StoredValue<Vec<ent_types::personnels::FonctionCatalogueDto>>,
) -> impl IntoView {
    let _ = catalogue;
    let adresse = move || peut_inviter(&etat.email.get());
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        if !adresse() {
            etat.inviter.set(false);
        }
        etat.etape.set(Etape::Recapitulatif);
    };
    view! {
        <section class="arv-section" aria-labelledby="arv-acces">
            <h2 id="arv-acces" class="vs-section-titre">"L'accès au compte"</h2>
            <form class="arv-formulaire" on:submit=soumettre novalidate=true>
                {move || (!adresse()).then(|| view! {
                    <Alerte niveau=Niveau::Avertissement titre="Aucune adresse e-mail valide : l'invitation ne peut pas partir maintenant. Vous pourrez l'envoyer depuis la fiche, ou inviter au guichet par QR code."/>
                })}
                <Case id="arv-inviter" libelle="Envoyer l'invitation par e-mail à la fin de l'arrivée" coche=etat.inviter desactive=Signal::derive(move || !adresse())/>
                <Selection
                    id="arv-profil"
                    libelle="Profil de l'accès"
                    valeur=etat.profil
                    options=options_profils()
                    desactive=Signal::derive(move || !etat.inviter.get())
                    aide="Le serveur refuse un profil que votre propre profil ne permet pas d'accorder."
                />
                <Navigation etat=etat/>
            </form>
        </section>
    }
}

#[component]
fn Recapitulatif(
    etat: Etat,
    catalogue: StoredValue<Vec<ent_types::personnels::FonctionCatalogueDto>>,
) -> impl IntoView {
    let fonction_libelle = move || {
        let code = etat.fonction.get();
        (!code.is_empty()).then(|| {
            catalogue.with_value(|c| {
                c.iter()
                    .find(|f| f.code == code)
                    .map(|f| f.libelle.clone())
                    .unwrap_or(code)
            })
        })
    };
    let lignes = move || {
        let profil = etat.inviter.get().then(|| etat.profil.get());
        lignes_recapitulatif(
            &etat.personne(),
            etat.choix.get(),
            &etat.engagement(),
            fonction_libelle().as_deref(),
            profil.as_deref(),
        )
    };
    let notifications = use_notifications();
    let lancer = move |_| {
        if etat.en_cours.get_untracked() {
            return;
        }
        etat.erreur.set(None);
        etat.en_cours.set(true);
        spawn_local(async move {
            match executer(etat).await {
                Ok(Suite::Termine) => {
                    notifications.succes("Arrivée enregistrée.".to_string());
                }
                Ok(Suite::ATrancher) => {
                    etat.etape.set(Etape::Personne);
                }
                Err(m) => etat.erreur.set(Some(m)),
            }
            etat.en_cours.set(false);
        });
    };
    view! {
        <section class="arv-section" aria-labelledby="arv-recap">
            <h2 id="arv-recap" class="vs-section-titre">"Récapitulatif"</h2>
            {move || etat.commence().then(|| view! {
                <Alerte niveau=Niveau::Avertissement titre="L'arrivée est commencée : la personne est créée, la suite reprend là où elle s'est arrêtée."/>
            })}
            <dl class="arv-recap">
                {move || lignes().into_iter().map(|(t, v)| view! {
                    <div class="arv-recap__ligne"><dt>{t}</dt><dd>{v}</dd></div>
                }).collect_view()}
            </dl>
            <p class="texte-attenue">"Les services et les missions se préparent ensuite, depuis la fiche de l'agent."</p>
            <div class="arv-actions">
                {move || etape_modifiable(Etape::Acces, &etat.avancement.get()).then(|| view! {
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| etat.etape.set(Etape::Acces))>"Précédent"</Bouton>
                })}
                <Bouton variante=Variante::Primaire en_cours=etat.en_cours on_click=Callback::new(lancer)>
                    {move || if etat.commence() { "Reprendre l'arrivée" } else { "Enregistrer l'arrivée" }}
                </Bouton>
                // La personne créée ne se modifie plus ; l'engagement et la fonction pas encore écrits se corrigent
                // par « Précédent » après un refus. La fiche de l'agent reste accessible.
                {move || etat.avancement.get().agent.map(|id| view! {
                    <LienBouton href=format!("/web/personnels/agents/{id}") variante=Variante::Secondaire>
                        "Terminer depuis la fiche de l'agent"
                    </LienBouton>
                })}
            </div>
        </section>
    }
}

enum Suite {
    Termine,
    /// Des personnes ressemblent à celle saisie : retour à la première étape pour trancher.
    ATrancher,
}

/// Enchaîne les écritures restantes ; chaque réussite est notée avant la suivante (reprise possible).
async fn executer(etat: Etat) -> Result<Suite, String> {
    let client = session::client();
    let a_fonction = !etat.fonction.get_untracked().is_empty();
    let inviter = etat.inviter.get_untracked();
    for action in actions_restantes(&etat.avancement.get_untracked(), a_fonction, inviter) {
        match action {
            Action::CreerAgent => {
                let corps = corps_creation(&etat.personne(), etat.choix.get_untracked());
                match client.creer_agent(&corps).await.map_err(message_echec)? {
                    ResultatCreationAgent::Cree(c) => {
                        etat.avertissements.set(c.avertissements.clone());
                        etat.avancement.update(|a| a.agent = Some(c.agent_id));
                    }
                    ResultatCreationAgent::AConfirmer(l) => {
                        etat.correspondances.set(l);
                        return Ok(Suite::ATrancher);
                    }
                }
            }
            Action::AjouterEngagement => {
                let agent = agent_cree(&etat)?;
                let corps = corps_engagement(&etat.engagement())
                    .ok_or_else(|| "L'engagement saisi n'est pas valide.".to_string())?;
                client
                    .ajouter_engagement(agent, &corps)
                    .await
                    .map_err(|e| echec_apres_creation("L'engagement", e))?;
                etat.avancement.update(|a| a.engagement = true);
            }
            Action::AjouterFonction => {
                let agent = agent_cree(&etat)?;
                let du = corps_engagement(&etat.engagement()).and_then(|c| c.du);
                let corps = corps_fonction(&etat.fonction.get_untracked(), du);
                client
                    .ajouter_fonction_agent(agent, &corps)
                    .await
                    .map_err(|e| echec_apres_creation("La fonction", e))?;
                etat.avancement.update(|a| a.fonction = true);
            }
            Action::Inviter => {
                let agent = agent_cree(&etat)?;
                client
                    .inviter_agent_par_email(agent, &etat.profil.get_untracked())
                    .await
                    .map_err(|e| echec_apres_creation("L'invitation", e))?;
                etat.avancement.update(|a| a.invitation = true);
            }
        }
    }
    Ok(Suite::Termine)
}

fn agent_cree(etat: &Etat) -> Result<Uuid, String> {
    etat.avancement
        .get_untracked()
        .agent
        .ok_or_else(|| "La personne n'est pas encore créée.".to_string())
}

fn echec_apres_creation(quoi: &str, e: ent_web_api::ApiError) -> String {
    format!(
        "{quoi} n'a pas pu être enregistré(e). Ce qui est déjà fait est conservé : corrigez puis reprenez. {}",
        message_echec(e)
    )
}

#[component]
fn Termine(etat: Etat) -> impl IntoView {
    let agent = etat.avancement.get_untracked().agent;
    let fiche = agent.map(|id| format!("/web/personnels/agents/{id}"));
    let invitation = etat.avancement.get_untracked().invitation;
    view! {
        <section class="arv-section" aria-labelledby="arv-fini">
            <h2 id="arv-fini" class="vs-section-titre">"Arrivée enregistrée"</h2>
            <p>
                <Badge libelle="Terminé" ton=ent_web_ui::TonEtat::Ok/>
                {if invitation { " L'invitation est partie par e-mail." } else { " Aucune invitation envoyée pour le moment." }}
            </p>
            {move || etat.avertissements.get().iter().map(|c| view! {
                <Alerte niveau=Niveau::Info titre=libelle_avertissement(c)/>
            }).collect_view()}
            <h3 class="vs-section-titre">"Pour finir"</h3>
            <ul class="arv-suite">
                <li>"Services : les attribuer dans la préparation de la répartition."</li>
                <li>"Missions : nommer un professeur principal ou un référent."</li>
                <li>"Disciplines, qualifications : à compléter sur la fiche."</li>
            </ul>
            <div class="arv-actions">
                {fiche.map(|f| view! { <LienBouton href=f variante=Variante::Primaire>"Ouvrir la fiche"</LienBouton> })}
                <LienBouton href=REPARTITION_PERSONNEL.to_string() variante=Variante::Secondaire>"Répartition des services"</LienBouton>
                <LienBouton href=MISSIONS_PERSONNEL.to_string() variante=Variante::Secondaire>"Missions"</LienBouton>
                <LienBouton href="/web/personnels/arrivee".to_string() variante=Variante::Discret>"Accueillir une autre personne"</LienBouton>
            </div>
        </section>
    }
}

/// Correspondances à trancher : placées sous l'étape « personne » quand le serveur n'a rien écrit.
#[component]
fn Correspondances(etat: Etat) -> impl IntoView {
    view! {
        {move || {
            let l = etat.correspondances.get();
            (!l.is_empty()).then(|| view! {
                <section class="arv-section" aria-labelledby="arv-corr">
                    <h2 id="arv-corr" class="vs-section-titre">"Cette personne est-elle déjà connue ?"</h2>
                    <p class="texte-attenue">"Des personnes ressemblent à celle saisie. Rien n'est écrit tant que vous n'avez pas choisi."</p>
                    <ul class="arv-correspondances">
                        {l.into_iter().map(|c| {
                            let id = c.personne_id;
                            let deja_agent = c.est_agent;
                            let texte = phrase_correspondance(&c);
                            view! {
                                <li class="arv-correspondance">
                                    <span>{texte}</span>
                                    {c.a_un_compte.then(|| view! { <Badge libelle="A un compte" ton=ent_web_ui::TonEtat::Info/> })}
                                    {deja_agent.then(|| view! { <Badge libelle="Déjà agent" ton=ent_web_ui::TonEtat::Avertissement/> })}
                                    <Bouton variante=Variante::Secondaire desactive=deja_agent on_click=Callback::new(move |_| {
                                        etat.choix.set(ChoixPersonne::Existante(id));
                                        etat.etape.set(Etape::Engagement);
                                    })>"C'est cette personne"</Bouton>
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
                        etat.choix.set(ChoixPersonne::NouvelleConfirmee);
                        etat.etape.set(Etape::Engagement);
                    })>"Aucune : créer une nouvelle personne"</Bouton>
                </section>
            })
        }}
    }
}
