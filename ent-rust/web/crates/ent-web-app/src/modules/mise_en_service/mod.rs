//! **Mise en service** (socle 28) : les trois portes et ce qu'elles attendent, les étapes du paramétrage, l'essai de l'avis d'absence ;
//! et à côté les modules, l'activation des comptes, le contrat. Le serveur vérifie tout : l'écran ne fait que montrer.

mod activation;
mod contrat;
mod doublon;
mod lettres;
mod mes_notes;
pub mod modele;
pub mod modele_doublon;
mod modules;

pub use activation::PageActivation;
pub use contrat::PageMonContrat;
pub use doublon::PageDoublon;
pub use lettres::PageSeanceActivation;
pub use mes_notes::PageMesNotes;
pub use modules::PageModules;

use ent_types::mise_en_service::*;
use ent_web_ui::{
    Alerte, Badge, Bouton, Case, ChampTexte, EnTetePage, EtatVide, LienBouton, Niveau, Selection,
    Squelette, Taille, TonEtat, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;

use crate::noyau::coquille::{use_droits, use_droits_moteur};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::temps::{date_heure_paris, date_heure_phrase, date_longue};
use crate::noyau::{navigation, session};

#[component]
pub fn PageMiseEnService() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let donnees = LocalResource::new(move || {
        version.track();
        async { session::client().mise_en_service().await }
    });
    let recharger = Callback::new(move |_| version.update(|v| *v += 1));
    let moteur = use_droits_moteur();
    let a = move |action: &str| moteur.get().a_etablissement(action);
    view! {
        <Title text="Mise en service"/>
        <EnTetePage
            surtitre="Administration".to_string()
            titre="Mise en service".to_string()
            sous_titre="Trois portes à ouvrir dans l'ordre. ScolIA vérifie ce qu'elle peut et vous dit ce qui manque.".to_string()
        />
        <p class="mac-liens">
            {move || a("modules.activer").then(|| view! { <LienBouton href=navigation::MODULES variante=Variante::Secondaire>"Modules"</LienBouton> })}
            {move || a("comptes.activer_lot").then(|| view! { <LienBouton href=navigation::ACTIVATION variante=Variante::Secondaire>"Comptes à activer"</LienBouton> })}
            <LienBouton href=navigation::DOUBLON variante=Variante::Secondaire>"Comparer avec l'ancien logiciel"</LienBouton>
            {move || a("contrat.lire").then(|| view! { <LienBouton href=navigation::MON_CONTRAT variante=Variante::Secondaire>"Mon contrat"</LienBouton> })}
            <a href="/web/api/mise-en-service/dossier/pdf" target="_blank" rel="noopener">"Dossier à imprimer (nouvel onglet)"</a>
        </p>
        {move || match donnees.get() {
            None => view! { <Squelette lignes=8 libelle="Vérification en cours…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=recharger/> }.into_any(),
            Some(Ok(v)) => view! { <Contenu vue=v recharger=recharger/> }.into_any(),
        }}
        <Journal version=version/>
    }
}

#[component]
fn Contenu(vue: MiseEnServiceVue, recharger: Callback<()>) -> impl IntoView {
    let (gerer, ouvrir) = (vue.peut_gerer, vue.peut_ouvrir);
    let test = vue.dernier_test;
    view! {
        <div class="mes-portes">
            {vue.portes.into_iter().map(|p| view! { <Porte porte=p gerer=gerer ouvrir=ouvrir recharger=recharger/> }).collect_view()}
        </div>
        <EssaiAvis dernier=test gerer=gerer recharger=recharger/>
        <Etapes etapes=vue.etapes gerer=gerer recharger=recharger/>
        {gerer.then(|| view! { <Reglage reglage=vue.reglage referents=vue.referents_possibles recharger=recharger/> })}
    }
}

#[component]
fn Porte(porte: PorteVue, gerer: bool, ouvrir: bool, recharger: Callback<()>) -> impl IntoView {
    let ecriture = Ecriture::nouveau(recharger);
    let code = StoredValue::new(porte.code.clone());
    let motif = RwSignal::new(String::new());
    let prevue = RwSignal::new(porte.prevue_le.map(|d| d.to_string()).unwrap_or_default());
    let ouverte = porte.ouverte;
    let prete = porte.prete;
    let (etat, ton) = match (ouverte, prete) {
        (true, _) => ("Ouverte", TonEtat::Ok),
        (false, true) => ("Prête à ouvrir", TonEtat::Info),
        (false, false) => ("Fermée", TonEtat::Neutre),
    };
    let titre_id = format!("mes-porte-{}", porte.code);
    let titre_ref = titre_id.clone();
    let avancement = modele::avancement(&porte.prerequis);
    let change = porte.change_le.map(|le| {
        let par = porte
            .change_par
            .clone()
            .unwrap_or_else(|| "la plateforme".into());
        format!("Dernier changement le {} par {par}.", date_heure_phrase(le))
    });
    let motif_affiche = porte
        .motif
        .filter(|_| !ouverte)
        .map(|m| format!("Motif : {m}"));
    let changer = move |ouvrir: bool| {
        let b = ChangerPorte {
            ouvrir,
            motif: Some(motif.get_untracked()).filter(|m| !m.trim().is_empty()),
        };
        ecriture.lancer(async move {
            session::client()
                .porte_changer(&code.get_value(), &b)
                .await?;
            Ok(if ouvrir {
                "Porte ouverte."
            } else {
                "Porte fermée."
            }
            .to_string())
        });
    };
    let planifier = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let b = PlanifierPorte {
            prevue_le: prevue.get_untracked().parse().ok(),
        };
        ecriture.lancer(async move {
            session::client()
                .porte_planifier(&code.get_value(), &b)
                .await?;
            Ok("Date visée enregistrée.".to_string())
        });
    };
    let champ_date = format!("mes-date-{}", porte.code);
    let conseillee = date_conseillee(&porte.code, crate::noyau::temps::aujourdhui())
        .filter(|d| porte.prevue_le != Some(*d));
    let champ_motif = format!("mes-motif-{}", porte.code);
    view! {
        <section class="mes-porte" aria-labelledby=titre_ref>
            <div class="mes-porte__tete">
                <h2 id=titre_id>{porte.titre}</h2>
                <Badge libelle=etat ton=ton/>
                <span class="texte-attenue">{avancement}</span>
            </div>
            <p class="texte-attenue">{porte.effet}</p>
            {change.map(|c| view! { <p class="texte-attenue">{c}</p> })}
            {motif_affiche.map(|m| view! { <p>{m}</p> })}
            <ul class="mes-points">
                {porte.prerequis.into_iter().map(|p| view! { <Point p=p gerer=gerer ouvrir=ouvrir recharger=recharger/> }).collect_view()}
            </ul>
            <RetourEcriture ecriture=ecriture/>
            {(ouvrir && !ouverte).then(|| view! {
                <Bouton desactive=Signal::stored(!prete) en_cours=Signal::derive(move || ecriture.en_cours.get())
                    on_click=Callback::new(move |_| changer(true))>"Ouvrir cette porte"</Bouton>
            })}
            {(!ouverte && !prete).then(|| view! { <p class="texte-attenue">"La porte s'ouvre quand tous les points sont prêts."</p> })}
            {(ouvrir && ouverte).then(|| view! {
                <details class="mac-details">
                    <summary>"Fermer cette porte"</summary>
                    <p class="texte-attenue">"Rien n'est effacé. La porte se rouvre quand tous ses points sont prêts."</p>
                    <ChampTexte id=champ_motif libelle="Pourquoi" valeur=motif requis=true/>
                    <p><Bouton variante=Variante::Danger en_cours=Signal::derive(move || ecriture.en_cours.get())
                        on_click=Callback::new(move |_| changer(false))>"Fermer"</Bouton></p>
                </details>
            })}
            {(gerer && !ouverte).then(|| view! {
                <form class="mac-formulaire mac-formulaire--ligne" on:submit=planifier novalidate>
                    <ChampTexte id=champ_date libelle="Date visée (pour s'organiser)" valeur=prevue genre="date"/>
                    <Bouton soumettre=true variante=Variante::Secondaire>"Noter la date"</Bouton>
                    {conseillee.map(|d| view! {
                        <Bouton variante=Variante::Discret on_click=Callback::new(move |_| prevue.set(d.to_string()))>
                            {format!("Date conseillée : {}", date_longue(d))}
                        </Bouton>
                    })}
                </form>
            })}
        </section>
    }
}

#[component]
fn Point(p: PrerequisVue, gerer: bool, ouvrir: bool, recharger: Callback<()>) -> impl IntoView {
    let ecriture = Ecriture::nouveau(recharger);
    let g = modele::gestes(&p, gerer, ouvrir);
    let (etat, ton) = modele::etat_prerequis(&p.etat);
    let code = StoredValue::new(p.code.clone());
    let reference = RwSignal::new(String::new());
    let envoyer = move |rempli: bool, deroger: bool| {
        let b = AttesterPrerequis {
            rempli,
            deroger,
            reference: Some(reference.get_untracked()),
        };
        ecriture.lancer(async move {
            session::client()
                .prerequis_declarer(&code.get_value(), &b)
                .await?;
            Ok(if rempli {
                "Noté."
            } else {
                "Déclaration retirée."
            }
            .to_string())
        });
    };
    let champ = format!("mes-ref-{}", p.code);
    let auteur = p.le.map(|le| {
        format!(
            "{}, le {}",
            p.par.clone().unwrap_or_default(),
            date_heure_phrase(le)
        )
    });
    let plateforme = p.mode == "operateur" && p.etat == "manquant";
    let lien = p.lien.filter(|_| p.etat == "manquant");
    let aide_champ = if g.attester {
        "La preuve : date, nom du document, personne."
    } else {
        "Dites en une phrase pourquoi vous passez outre."
    };
    view! {
        <li class="mes-point">
            <div class="mes-point__tete">
                <Badge libelle=etat ton=ton/>
                <span class="mes-point__titre">{p.libelle}</span>
            </div>
            <p class="texte-attenue">{p.aide}</p>
            {p.detail.map(|d| view! { <p>{d}</p> })}
            {auteur.map(|a| view! { <p class="texte-attenue">{a}</p> })}
            {plateforme.then(|| view! { <p class="texte-attenue">"Ce point est rempli par l'équipe ScolIA."</p> })}
            {lien.map(|l| view! { <p><a href=l>"Aller à l'écran"</a></p> })}
            {(g.attester || g.deroger).then(|| view! {
                <details class="mac-details">
                    <summary>{if g.attester { "Attester ce point" } else { "Passer outre" }}</summary>
                    <ChampTexte id=champ libelle="Précision" valeur=reference aide=aide_champ requis=true/>
                    <p class="mac-liens">
                        {g.attester.then(|| view! { <Bouton taille=Taille::Compacte on_click=Callback::new(move |_| envoyer(true, false))>"J'atteste"</Bouton> })}
                        {g.deroger.then(|| view! { <Bouton taille=Taille::Compacte variante=Variante::Secondaire on_click=Callback::new(move |_| envoyer(true, true))>"Passer outre"</Bouton> })}
                    </p>
                </details>
            })}
            {g.retirer.then(|| view! {
                <Bouton taille=Taille::Compacte variante=Variante::Discret on_click=Callback::new(move |_| envoyer(false, false))>"Retirer"</Bouton>
            })}
            <RetourEcriture ecriture=ecriture/>
        </li>
    }
}

#[component]
fn EssaiAvis(dernier: Option<TestAvis>, gerer: bool, recharger: Callback<()>) -> impl IntoView {
    let ecriture = Ecriture::nouveau(recharger);
    let attente = dernier
        .as_ref()
        .filter(|t| t.resultat == "envoye")
        .map(|t| t.id);
    let phrase = dernier.map(|t| {
        let r = match t.resultat.as_str() {
            "recu" => "reçu",
            "envoye" => "parti, réception à confirmer",
            _ => "non reçu",
        };
        format!(
            "Dernier essai le {} par {} : {r}.",
            date_heure_phrase(t.envoye_le),
            t.par
        )
    });
    let repondre = move |id: uuid::Uuid, recu: bool| {
        ecriture.lancer(async move {
            session::client().essai_avis_repondre(id, recu).await?;
            Ok("Réponse notée.".to_string())
        });
    };
    view! {
        <section class="mac-section" aria-labelledby="mes-avis">
            <h2 id="mes-avis">"Essayer l'avis d'absence"</h2>
            <p class="texte-attenue">
                "Prévenir les familles d'une absence est une obligation dès le premier jour. Envoyez-vous un avis d'essai, puis dites si vous l'avez reçu."
            </p>
            <p>{phrase.unwrap_or_else(|| "Aucun essai pour l'instant.".into())}</p>
            <RetourEcriture ecriture=ecriture/>
            <p class="mac-liens">
                {attente.map(|id| view! {
                    <Bouton on_click=Callback::new(move |_| repondre(id, true))>"Je l'ai reçu"</Bouton>
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| repondre(id, false))>"Il n'est pas arrivé"</Bouton>
                })}
                {gerer.then(|| view! {
                    <Bouton variante=Variante::Secondaire en_cours=Signal::derive(move || ecriture.en_cours.get())
                        on_click=Callback::new(move |_| ecriture.lancer(async move {
                            let t = session::client().essai_avis_envoyer().await?;
                            Ok(if t.resultat == "echec" { "L'avis n'est pas parti : l'envoi de courriels est à vérifier." }
                               else { "Avis envoyé à votre adresse. Regardez votre boîte." }.to_string())
                        }))>"M'envoyer un avis d'essai"</Bouton>
                })}
            </p>
        </section>
    }
}

#[component]
fn Etapes(etapes: Vec<EtapeVue>, gerer: bool, recharger: Callback<()>) -> impl IntoView {
    let ecriture = Ecriture::nouveau(recharger);
    let faites = etapes.iter().filter(|e| e.faite).count();
    let total = etapes.len();
    view! {
        <section class="mac-section" aria-labelledby="mes-etapes">
            <h2 id="mes-etapes">"Préparer l'établissement"</h2>
            <p class="texte-attenue">{format!("{faites} étapes sur {total} faites. L'ordre est conseillé, pas imposé.")}</p>
            <RetourEcriture ecriture=ecriture/>
            <ol class="mes-etapes">
                {etapes.into_iter().map(|e| {
                    let (libelle, ton) = if e.faite { ("Fait", TonEtat::Ok) } else { ("À faire", TonEtat::Neutre) };
                    let cochable = gerer && !e.automatique;
                    let faite = e.faite;
                    let code = StoredValue::new(e.code);
                    let bouton = if faite { "Remettre à faire" } else { "C'est fait" };
                    let accessible = format!("{bouton} : {}", e.titre);
                    view! {
                        <li class="mes-etape">
                            <Badge libelle=libelle ton=ton/>
                            <span class="mes-etape__corps">
                                <a href=e.lien>{e.titre}</a>
                                <span class="texte-attenue">{e.description}</span>
                            </span>
                            {cochable.then(|| view! {
                                <Bouton taille=Taille::Compacte variante=Variante::Discret libelle_accessible=accessible
                                    on_click=Callback::new(move |_| ecriture.lancer(async move {
                                        session::client().etape_cocher(&code.get_value(), !faite).await?;
                                        Ok("Étape enregistrée.".to_string())
                                    }))>{bouton}</Bouton>
                            })}
                        </li>
                    }
                }).collect_view()}
            </ol>
        </section>
    }
}

#[component]
fn Reglage(
    reglage: ReglageMiseEnService,
    referents: Vec<PersonneChoix>,
    recharger: Callback<()>,
) -> impl IntoView {
    let ecriture = Ecriture::nouveau(recharger);
    let id = |u: Option<uuid::Uuid>| RwSignal::new(u.map(|x| x.to_string()).unwrap_or_default());
    let numerique = id(reglage.referent_numerique);
    let support = id(reglage.referent_support);
    let seuil = RwSignal::new(reglage.seuil_personnels.to_string());
    let relances = RwSignal::new(reglage.relances_auto);
    let fermeture = RwSignal::new(reglage.invitations_jours.to_string());
    let premiere = RwSignal::new(reglage.relance_premiere_jours.to_string());
    let seconde = RwSignal::new(reglage.relance_seconde_jours.to_string());
    let durees = modele::choix_fermeture(reglage.invitations_jours);
    let mut choix = vec![(String::new(), "Personne pour l'instant".to_string())];
    choix.extend(referents.into_iter().map(|p| (p.id.to_string(), p.nom)));
    let choix2 = choix.clone();
    let enregistrer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let Ok(s) = seuil.get_untracked().trim().parse::<i16>() else {
            ecriture.erreur.set(Some(
                "La part des comptes est un nombre entre 0 et 100.".into(),
            ));
            return;
        };
        let (Ok(p), Ok(q)) = (
            premiere.get_untracked().trim().parse::<i16>(),
            seconde.get_untracked().trim().parse::<i16>(),
        ) else {
            ecriture
                .erreur
                .set(Some("Les délais de relance sont des nombres de jours.".into()));
            return;
        };
        let b = ReglageMiseEnService {
            referent_numerique: numerique.get_untracked().parse().ok(),
            referent_support: support.get_untracked().parse().ok(),
            seuil_personnels: s,
            relances_auto: relances.get_untracked(),
            invitations_jours: fermeture.get_untracked().parse().unwrap_or(60),
            relance_premiere_jours: p,
            relance_seconde_jours: q,
        };
        ecriture.lancer(async move {
            session::client().mise_en_service_regler(&b).await?;
            Ok("Réglages enregistrés.".to_string())
        });
    };
    view! {
        <section class="mac-section" aria-labelledby="mes-reglage">
            <h2 id="mes-reglage">"Référents et réglages"</h2>
            <form class="mac-formulaire" on:submit=enregistrer novalidate>
                <Selection id="mes-ref-num" libelle="Référent numérique" valeur=numerique options=choix aide="Suit la mise en service avec la direction."/>
                <Selection id="mes-ref-sup" libelle="Référent des familles" valeur=support options=choix2 aide="Répond aux difficultés de connexion."/>
                <ChampTexte id="mes-seuil" libelle="Comptes du personnel à activer avant d'ouvrir (en %)" valeur=seuil inputmode="numeric"/>
                <Case id="mes-relances" libelle="Relancer seul les comptes non activés, deux fois au plus" coche=relances/>
                <ChampTexte id="mes-relance-1" libelle="Première relance (jours après l'invitation)" valeur=premiere inputmode="numeric"/>
                <ChampTexte id="mes-relance-2" libelle="Seconde relance (jours après l'invitation)" valeur=seconde inputmode="numeric"/>
                <Selection id="mes-fermeture" libelle="Fermer une invitation restée sans réponse" valeur=fermeture options=durees
                    aide="Le compte reste au dossier. Une nouvelle invitation ou une lettre le rouvre."/>
                <RetourEcriture ecriture=ecriture/>
                <p><Bouton soumettre=true en_cours=Signal::derive(move || ecriture.en_cours.get())>"Enregistrer"</Bouton></p>
            </form>
        </section>
    }
}

#[component]
fn Journal(version: RwSignal<u32>) -> impl IntoView {
    let ouvert = RwSignal::new(false);
    let donnees = LocalResource::new(move || {
        version.track();
        let o = ouvert.get();
        async move {
            if o {
                Some(session::client().mise_en_service_journal().await)
            } else {
                None
            }
        }
    });
    let recharger = Callback::new(move |_| version.update(|v| *v += 1));
    view! {
        <details class="mac-details" on:toggle=move |_| ouvert.set(true)>
            <summary>"Historique des changements"</summary>
            {move || match donnees.get() {
                None | Some(None) => view! { <Squelette lignes=3 libelle="Chargement de l'historique…"/> }.into_any(),
                Some(Some(Err(e))) => view! { <ErreurChargement erreur=e on_reessayer=recharger/> }.into_any(),
                Some(Some(Ok(l))) if l.is_empty() => view! { <EtatVide titre="Rien pour l'instant"/> }.into_any(),
                Some(Some(Ok(l))) => view! {
                    <ul class="ui-liste">
                        {l.into_iter().map(|x| view! {
                            <li class="ui-ligne"><span>{x.resume}</span><span class="texte-attenue">{format!("{}, {}", date_heure_paris(x.le), x.par)}</span></li>
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </details>
    }
}

/// Rappel en tête d'un écran : module en doublon ou en suivi, module fermé, contrat suspendu.
#[component]
pub fn BandeauModule(
    etat: Memo<EtatModules>,
    #[prop(into)] chemin: Signal<String>,
) -> impl IntoView {
    let phrase = Memo::new(move |_| etat.with(|e| modele::bandeau(e, &chemin.get())));
    // Notes en doublon : le professeur vérifie les siennes d'ici (MSE-206).
    let droits = use_droits();
    let comparer = Memo::new(move |_| {
        droits.get().mes_classes && etat.with(|e| modele::notes_a_comparer(e, &chemin.get()))
    });
    move || {
        phrase.get().map(|p| {
            view! {
                <div class="mes-regime"><Alerte niveau=Niveau::Info titre=p>
                    {comparer.get().then(|| view! { <p><a href=navigation::COMPARER_MES_NOTES>"Comparer mes notes avec l'autre logiciel"</a></p> })}
                </Alerte></div>
            }
        })
    }
}

/// Page montrée à la place de l'ENT quand la porte de la personne est fermée.
#[component]
pub fn PorteFermee(
    #[prop(into)] message: String,
    prevue_le: Option<chrono::NaiveDate>,
    on_deconnexion: Callback<()>,
) -> impl IntoView {
    view! {
        <Title text="Bientôt ouvert"/>
        <EnTetePage titre="Bientôt ouvert".to_string()/>
        <Alerte niveau=Niveau::Info titre="Votre compte est prêt.">
            <p>{message}</p>
            {prevue_le.map(|d| view! { <p>{format!("Date prévue : {}.", date_longue(d))}</p> })}
        </Alerte>
        <p class="mac-liens"><Bouton variante=Variante::Secondaire on_click=on_deconnexion>"Se déconnecter"</Bouton></p>
    }
}
