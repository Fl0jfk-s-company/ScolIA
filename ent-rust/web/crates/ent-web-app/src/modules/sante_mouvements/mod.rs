//! Mouvements de l'infirmerie (socle 34, lot S2a, écrans SW1) : `/web/sante/mouvements`. Le professeur envoie un
//! élève et suit son billet de retour ; l'infirmerie reçoit (arrivée, repos, issue, validation des premiers
//! secours) ; la vie scolaire voit qui est présent, en route ou à rechercher. Aucun motif ni soin : le domaine
//! n'en porte pas. Droits, cercle de soins, confidentialité et N-0 sont décidés par le serveur ; les données de
//! santé ne sont affichées qu'à l'écran (jamais dans l'adresse ni le stockage du navigateur).

mod famille;
pub mod modele;

use ent_web_api::{
    EleveSignale, EnvoiSuivi, EtatInfirmerie, FileInfirmerie, MouvementSante, VueVieScolaireSante,
};
use ent_web_ui::{
    AccesRefuse, Alerte, Badge, Bouton, Case, ChampTexte, EnTetePage, EtatVide, Niveau, Selection,
    Squelette, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::composants_metier::recherche_eleve::RechercheEleve;
use crate::modules::sante_registre::CarteInfirmerie;
use crate::noyau::coquille::{use_droits, use_droits_moteur};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use modele::{
    choix_issue, depuis, detail_mouvement, heure_paris, libelle_statut_envoi, options_de,
    titre_etat, ton_etat, ton_statut_envoi, valider_repos, valider_secours, CONTEXTES, ISSUES,
    ISSUES_SECOURS, MESURES_SECOURS, NUMEROS_SECOURS,
};

/// Secours appelés depuis cet écran, arrivée pas encore notée : (mouvement, élève). Le registre garde la
/// saisie différée pour les autres.
#[derive(Clone, Copy)]
struct SecoursAttendus(RwSignal<Vec<(Uuid, String)>>);

#[component]
pub fn PageMouvementsSante() -> impl IntoView {
    provide_context(famille::FicheOuverte(RwSignal::new(None)));
    provide_context(SecoursAttendus(RwSignal::new(Vec::new())));
    let droits = use_droits();
    let moteur = use_droits_moteur();
    let ctx = session::use_session();
    view! {
        <Title text="Envois à l'infirmerie"/>
        <EnTetePage
            surtitre="Santé".to_string()
            titre="Infirmerie : envois et présents".to_string()
            sous_titre="Envoyer un élève, le recevoir, savoir où il est. Aucun motif n'est demandé ni affiché.".to_string()
        />
        {move || match ctx.moi.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ctx.moi.refetch())/> }.into_any(),
            Some(Ok(_)) if !droits.get().personnel
                || !(moteur.get().peut_envoyer_sante()
                    || moteur.get().a("sante.premiers_secours")
                    || moteur.get().peut_saisir_registre_sante()
                    || moteur.get().peut_lire_mouvements_sante()) => {
                view! { <AccesRefuse message="Cette page est réservée aux personnes qui envoient des élèves à l'infirmerie, aux soignants et à la vie scolaire."/> }.into_any()
            }
            Some(Ok(_)) => view! { <Mouvements/> }.into_any(),
        }}
    }
}

#[component]
fn Mouvements() -> impl IntoView {
    let moteur = use_droits_moteur();
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    view! {
        <RetourEcriture ecriture=ecriture/>
        <Etat ecriture=ecriture version=version/>
        {move || moteur.get().peut_envoyer_sante().then(|| view! { <Envoi ecriture=ecriture version=version/> })}
        {move || moteur.get().peut_saisir_registre_sante().then(|| view! {
            <AttenteSecours ecriture=ecriture/>
            <File ecriture=ecriture version=version/>
        })}
        {move || moteur.get().peut_lire_mouvements_sante().then(|| view! { <VieScolaire version=version/> })}
    }
}

#[component]
fn BandeauEtat(etat: EtatInfirmerie) -> impl IntoView {
    let consigne = etat.consigne.clone();
    view! {
        <div class="smv-etat">
            <Badge libelle=titre_etat(&etat) ton=ton_etat(&etat)/>
            {consigne.map(|c| view! {
                <Alerte niveau=Niveau::Avertissement titre="Consigne">
                    <p>{c}</p>
                </Alerte>
            })}
        </div>
    }
}

#[component]
fn Etat(ecriture: Ecriture, version: RwSignal<u32>) -> impl IntoView {
    let secours = use_droits_moteur()
        .get_untracked()
        .a("sante.premiers_secours");
    let etat = LocalResource::new(move || {
        let _ = version.get();
        async { session::client().sante_etat_infirmerie().await }
    });
    view! {
        <section class="smv-section" aria-labelledby="smv-etat">
            <h2 id="smv-etat" class="vs-section-titre">"État de l'infirmerie"</h2>
            <CarteInfirmerie/>
            {move || match etat.get() {
                None => view! { <Squelette lignes=1 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| etat.refetch())/> }.into_any(),
                Some(Ok(e)) => view! {
                    <BandeauEtat etat=e/>
                    {secours.then(|| view! { <PremiersSecours ecriture=ecriture/> })}
                }.into_any(),
            }}
        </section>
    }
}

// ── Premiers secours (vie scolaire) ────────────────────────────────────────────────────────────

/// Saisie par codes, sans texte libre ; l'infirmière valide. Le serveur refuse en journée si
/// l'infirmerie est ouverte.
#[component]
fn PremiersSecours(ecriture: Ecriture) -> impl IntoView {
    let choisi = RwSignal::new(None::<(Uuid, String)>);
    let contexte = RwSignal::new("journee".to_string());
    let issue = RwSignal::new("retour_classe".to_string());
    let numero = RwSignal::new(String::new());
    let coches: Vec<(&'static str, &'static str, RwSignal<bool>)> = MESURES_SECOURS
        .iter()
        .map(|(c, l)| (*c, *l, RwSignal::new(false)))
        .collect();
    let liste = StoredValue::new(coches.clone());
    let erreur = RwSignal::new(None::<String>);
    let envoyer = Callback::new(move |_| {
        let Some((eleve, _)) = choisi.get_untracked() else {
            ecriture.manque("Choisissez un élève.");
            return;
        };
        let mesures: Vec<String> = liste
            .get_value()
            .iter()
            .filter(|(_, _, s)| s.get_untracked())
            .map(|(c, _, _)| (*c).to_string())
            .collect();
        match valider_secours(&mesures, &issue.get_untracked(), &numero.get_untracked()) {
            Err(m) => erreur.set(Some(m.to_string())),
            Ok(n) => {
                erreur.set(None);
                let c = contexte.get_untracked();
                let i = issue.get_untracked();
                ecriture.lancer(async move {
                    session::client()
                        .sante_premiers_secours(eleve, &c, &mesures, &i, n.as_deref())
                        .await?;
                    Ok("Premiers secours enregistrés.".to_string())
                });
            }
        }
    });
    view! {
        <h3 class="smv-titre">"Saisir des premiers secours"</h3>
        <RechercheEleve id="smv-secours-eleve" libelle="Élève secouru" action="Choisir l'élève" on_choisir=Callback::new(move |e| choisi.set(Some(e)))/>
        {move || choisi.get().map(|(_, nom)| view! {
            <p>{format!("Élève choisi : {nom}")}</p>
        })}
        <Selection id="smv-secours-contexte" libelle="Contexte" valeur=contexte options=options_de(&CONTEXTES, None)/>
        <fieldset>
            <legend>"Mesures prises"</legend>
            {coches.into_iter().map(|(c, l, s)| view! { <Case id=format!("smv-mesure-{c}") libelle=l coche=s/> }).collect_view()}
        </fieldset>
        <Selection id="smv-secours-issue" libelle="Issue" valeur=issue options=options_de(&ISSUES_SECOURS, None)/>
        <Selection id="smv-secours-numero" libelle="Numéro appelé (si secours)" valeur=numero options=options_de(&NUMEROS_SECOURS, Some("—"))/>
        {move || erreur.get().map(|m| view! { <p class="smv-erreur" role="alert">{m}</p> })}
        <Bouton variante=Variante::Secondaire desactive=Signal::derive(move || choisi.get().is_none()) en_cours=ecriture.en_cours on_click=envoyer>"Enregistrer"</Bouton>
    }
}

// ── Professeur : envoi et billet de retour ─────────────────────────────────────────────────────

#[component]
fn Envoi(ecriture: Ecriture, version: RwSignal<u32>) -> impl IntoView {
    let choisi = RwSignal::new(None::<(Uuid, String)>);
    let urgent = RwSignal::new(false);
    let envois = LocalResource::new(move || {
        let _ = version.get();
        async { session::client().sante_mes_envois().await }
    });
    let envoyer = Callback::new(move |_| {
        if let Some((id, _)) = choisi.get_untracked() {
            let u = urgent.get_untracked();
            choisi.set(None);
            urgent.set(false);
            ecriture.lancer(async move {
                session::client().sante_envoyer(id, u).await?;
                Ok("Élève envoyé à l'infirmerie.".to_string())
            });
        }
    });
    view! {
        <section class="smv-section" aria-labelledby="smv-envoi">
            <h2 id="smv-envoi" class="vs-section-titre">"Envoyer un élève à l'infirmerie"</h2>
            <RechercheEleve id="smv-eleve" libelle="Rechercher un élève" action="Choisir l'élève" on_choisir=Callback::new(move |e| choisi.set(Some(e)))/>
            {move || choisi.get().map(|(_, nom)| view! {
                <div class="smv-choix">
                    <p>{format!("Élève choisi : {nom}")}</p>
                    <Case id="smv-urgent" libelle="Urgent" coche=urgent/>
                    <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=envoyer>"Envoyer à l'infirmerie"</Bouton>
                </div>
            })}
        </section>
        <section class="smv-section" aria-labelledby="smv-envois">
            <h2 id="smv-envois" class="vs-section-titre">"Mes envois du jour"</h2>
            {move || match envois.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement de vos envois…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| envois.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun envoi" message="Vous n'avez envoyé personne à l'infirmerie aujourd'hui."/> }.into_any(),
                Some(Ok(l)) => view! { <ListeEnvois envois=l/> }.into_any(),
            }}
        </section>
    }
}

#[component]
fn ListeEnvois(envois: Vec<EnvoiSuivi>) -> impl IntoView {
    view! {
        <ul class="smv-liste">
            {envois.into_iter().map(|e| view! {
                <li class="smv-ligne">
                    <strong>{e.eleve_nom.clone()}</strong>
                    <span class="texte-attenue">{format!("envoyé à {}", heure_paris(e.envoye_le))}</span>
                    <Badge libelle=libelle_statut_envoi(&e.statut) ton=ton_statut_envoi(&e.statut)/>
                    {e.retour_le.map(|r| view! { <span class="texte-attenue">{format!("retour à {}", heure_paris(r))}</span> })}
                </li>
            }).collect_view()}
        </ul>
    }
}

// ── Infirmerie : file, arrivée, repos, issue, validation ───────────────────────────────────────

#[component]
fn File(ecriture: Ecriture, version: RwSignal<u32>) -> impl IntoView {
    let file = LocalResource::new(move || {
        let _ = version.get();
        async { session::client().sante_file_infirmerie().await }
    });
    view! {
        <section class="smv-section" aria-labelledby="smv-file">
            <h2 id="smv-file" class="vs-section-titre">"File de l'infirmerie"</h2>
            {move || match file.get() {
                None => view! { <Squelette lignes=4 libelle="Chargement de la file…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| file.refetch())/> }.into_any(),
                Some(Ok(f)) => view! { <ContenuFile file=f ecriture=ecriture/> }.into_any(),
            }}
        </section>
        <ArriveeSeul ecriture=ecriture/>
    }
}

#[component]
fn ContenuFile(file: FileInfirmerie, ecriture: Ecriture) -> impl IntoView {
    let confidentiel = RwSignal::new(false);
    view! {
        <Case id="smv-conf" libelle="Arrivée confidentielle (aucun lieu publié, hors vue de la vie scolaire)" coche=confidentiel/>
        <h3 class="smv-titre">"En route"</h3>
        {if file.en_route.is_empty() {
            view! { <p class="texte-attenue">"Personne n'est en route."</p> }.into_any()
        } else {
            view! {
                <ul class="smv-liste">
                    {file.en_route.into_iter().map(|m| view! { <EnRoute m=m confidentiel=confidentiel ecriture=ecriture/> }).collect_view()}
                </ul>
            }.into_any()
        }}
        <h3 class="smv-titre">"Présents"</h3>
        {if file.presents.is_empty() {
            view! { <p class="texte-attenue">"Personne n'est à l'infirmerie."</p> }.into_any()
        } else {
            view! {
                <ul class="smv-liste">
                    {file.presents.into_iter().map(|m| view! { <Present m=m ecriture=ecriture/> }).collect_view()}
                </ul>
            }.into_any()
        }}
        <h3 class="smv-titre">"Premiers secours à valider"</h3>
        {if file.a_valider.is_empty() {
            view! { <p class="texte-attenue">"Aucun premier secours à valider."</p> }.into_any()
        } else {
            view! {
                <ul class="smv-liste">
                    {file.a_valider.into_iter().map(|m| view! { <AValider m=m ecriture=ecriture/> }).collect_view()}
                </ul>
            }.into_any()
        }}
    }
}

#[component]
fn Identite(m: MouvementSante) -> impl IntoView {
    view! {
        <div class="smv-ligne__tete">
            <strong>{m.eleve_nom.clone()}</strong>
            {m.classe.clone().map(|c| view! { <span>{c}</span> })}
            {m.urgent.then(|| view! { <Badge libelle="Urgent" ton=ent_web_ui::TonEtat::Mal/> })}
            {m.confidentiel.then(|| view! { <Badge libelle="Confidentiel" ton=ent_web_ui::TonEtat::Info/> })}
        </div>
        <p class="texte-attenue">{detail_mouvement(&m)}</p>
    }
}

#[component]
fn EnRoute(m: MouvementSante, confidentiel: RwSignal<bool>, ecriture: Ecriture) -> impl IntoView {
    let id = m.eleve_id;
    let arrive = Callback::new(move |_| {
        let c = confidentiel.get_untracked();
        ecriture.lancer(async move {
            session::client().sante_arrivee(id, "journee", c).await?;
            Ok("Arrivée enregistrée.".to_string())
        });
    });
    view! {
        <li class="smv-ligne">
            <Identite m=m/>
            <div class="smv-actions">
                <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=arrive>"Il est arrivé"</Bouton>
            </div>
        </li>
    }
}

#[component]
fn Present(m: MouvementSante, ecriture: Ecriture) -> impl IntoView {
    let mouvement = m.id;
    let repos = RwSignal::new("20".to_string());
    let issue = RwSignal::new(String::new());
    let numero = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let champ_repos = format!("smv-repos-{mouvement}");
    let champ_issue = format!("smv-issue-{mouvement}");
    let champ_numero = format!("smv-numero-{mouvement}");
    let attendus = use_context::<SecoursAttendus>();
    let poser_repos = Callback::new(move |_| match valider_repos(&repos.get_untracked()) {
        Err(m) => erreur.set(Some(m)),
        Ok(min) => {
            erreur.set(None);
            ecriture.lancer(async move {
                session::client().sante_repos(mouvement, min).await?;
                Ok("Repos enregistré.".to_string())
            });
        }
    });
    let clore = Callback::new(move |_| {
        match choix_issue(&issue.get_untracked(), &numero.get_untracked()) {
            Err(m) => erreur.set(Some(m.to_string())),
            Ok((i, n)) => {
                erreur.set(None);
                ecriture.lancer(async move {
                    let m = session::client()
                        .sante_issue(mouvement, &i, n.as_deref())
                        .await?;
                    if let (true, Some(a)) = (i == "secours", attendus) {
                        let _ = a.0.try_update(|l| l.push((m.id, m.eleve_nom)));
                    }
                    Ok("Issue enregistrée.".to_string())
                });
            }
        }
    });
    view! {
        <li class="smv-ligne">
            <Identite m=m/>
            <div class="smv-formulaire">
                <ChampTexte id=champ_repos libelle="Repos (minutes)" valeur=repos genre="number"/>
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=poser_repos>"Mettre au repos"</Bouton>
            </div>
            <div class="smv-formulaire">
                <Selection id=champ_issue libelle="Issue" valeur=issue options=options_de(&ISSUES, Some("—"))/>
                <Selection id=champ_numero libelle="Numéro appelé (si secours)" valeur=numero options=options_de(&NUMEROS_SECOURS, Some("—"))/>
                <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=clore>"Clore le mouvement"</Bouton>
            </div>
            {move || erreur.get().map(|m| view! { <p class="smv-erreur" role="alert">{m}</p> })}
            <famille::FamilleEtRemise mouvement=mouvement ecriture=ecriture/>
        </li>
    }
}

#[component]
fn AttenteSecours(ecriture: Ecriture) -> impl IntoView {
    let attendus = expect_context::<SecoursAttendus>();
    move || {
        let liste = attendus.0.get();
        (!liste.is_empty()).then(|| view! {
            <section class="smv-section" aria-labelledby="smv-secours-attendus">
                <h2 id="smv-secours-attendus" class="vs-section-titre">"Secours appelés"</h2>
                <ul class="smv-liste">
                    {liste.into_iter().map(|(id, nom)| {
                        let arrives = Callback::new(move |_| {
                            ecriture.lancer(async move {
                                session::client().sante_secours_arrives(id, None).await?;
                                let _ = attendus.0.try_update(|l| l.retain(|(i, _)| *i != id));
                                Ok("Arrivée des secours notée.".to_string())
                            });
                        });
                        view! {
                            <li class="smv-ligne">
                                <strong>{nom}</strong>
                                <div class="smv-actions">
                                    <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=arrives>"Les secours sont arrivés"</Bouton>
                                </div>
                            </li>
                        }
                    }).collect_view()}
                </ul>
            </section>
        })
    }
}

#[component]
fn AValider(m: MouvementSante, ecriture: Ecriture) -> impl IntoView {
    let id = m.id;
    let valider = Callback::new(move |_| {
        ecriture.lancer(async move {
            session::client().sante_valider_premiers_secours(id).await?;
            Ok("Premiers secours validés.".to_string())
        });
    });
    view! {
        <li class="smv-ligne">
            <Identite m=m/>
            <div class="smv-actions">
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=valider>"Valider"</Bouton>
            </div>
        </li>
    }
}

#[component]
fn ArriveeSeul(ecriture: Ecriture) -> impl IntoView {
    let choisi = RwSignal::new(None::<(Uuid, String)>);
    let contexte = RwSignal::new("journee".to_string());
    let confidentiel = RwSignal::new(false);
    let enregistrer = Callback::new(move |_| {
        if let Some((id, _)) = choisi.get_untracked() {
            let c = contexte.get_untracked();
            let conf = confidentiel.get_untracked();
            choisi.set(None);
            confidentiel.set(false);
            ecriture.lancer(async move {
                session::client().sante_arrivee(id, &c, conf).await?;
                Ok("Arrivée enregistrée.".to_string())
            });
        }
    });
    view! {
        <section class="smv-section" aria-labelledby="smv-seul">
            <h2 id="smv-seul" class="vs-section-titre">"Élève arrivé de lui-même"</h2>
            <RechercheEleve id="smv-eleve-seul" libelle="Rechercher un élève" action="Choisir l'élève" on_choisir=Callback::new(move |e| choisi.set(Some(e)))/>
            {move || choisi.get().map(|(_, nom)| view! {
                <div class="smv-choix">
                    <p>{format!("Élève choisi : {nom}")}</p>
                    <Selection id="smv-contexte" libelle="Contexte" valeur=contexte options=options_de(&CONTEXTES, None)/>
                    <Case id="smv-seul-conf" libelle="Confidentiel" coche=confidentiel/>
                    <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=enregistrer>"Enregistrer l'arrivée"</Bouton>
                </div>
            })}
        </section>
    }
}

// ── Vie scolaire : présents, en route, à rechercher ────────────────────────────────────────────

#[component]
fn VieScolaire(version: RwSignal<u32>) -> impl IntoView {
    let vue = LocalResource::new(move || {
        let _ = version.get();
        async { session::client().sante_vue_vie_scolaire().await }
    });
    view! {
        <section class="smv-section" aria-labelledby="smv-vs">
            <h2 id="smv-vs" class="vs-section-titre">"Vie scolaire : où sont les élèves"</h2>
            {move || match vue.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| vue.refetch())/> }.into_any(),
                Some(Ok(v)) => view! { <ContenuVieScolaire vue=v/> }.into_any(),
            }}
        </section>
    }
}

#[component]
fn Signales(titre: &'static str, vide: &'static str, eleves: Vec<EleveSignale>) -> impl IntoView {
    view! {
        <h3 class="smv-titre">{titre}</h3>
        {if eleves.is_empty() {
            view! { <p class="texte-attenue">{vide}</p> }.into_any()
        } else {
            view! {
                <ul class="smv-liste">
                    {eleves.into_iter().map(|e| view! {
                        <li class="smv-ligne">
                            <strong>{e.eleve_nom.clone()}</strong>
                            {e.classe.clone().map(|c| view! { <span>{c}</span> })}
                            <span class="texte-attenue">{depuis(e.depuis)}</span>
                            {e.en_repos.then(|| view! { <Badge libelle="Au repos" ton=ent_web_ui::TonEtat::Info/> })}
                            {e.urgent.then(|| view! { <Badge libelle="Urgent" ton=ent_web_ui::TonEtat::Mal/> })}
                        </li>
                    }).collect_view()}
                </ul>
            }.into_any()
        }}
    }
}

#[component]
fn ContenuVieScolaire(vue: VueVieScolaireSante) -> impl IntoView {
    view! {
        <BandeauEtat etat=vue.infirmerie/>
        <Signales titre="À rechercher" vide="Personne n'est parti sans autorisation." eleves=vue.a_rechercher/>
        <Signales titre="En route" vide="Personne n'est en route." eleves=vue.en_route/>
        <Signales titre="À l'infirmerie" vide="Personne n'est à l'infirmerie." eleves=vue.presents/>
    }
}
