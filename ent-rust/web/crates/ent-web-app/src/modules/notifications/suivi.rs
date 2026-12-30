//! Suivi des envois (socle 8, N13) : bruit, budget SMS et canaux, durées de conservation, journal. Destinations masquées
//! par le serveur ; les droits y sont aussi.

use ent_web_api::{ConservationEnvois, LigneEnvoi, PorteeDossier};
use ent_web_ui::{
    Alerte, Badge, Bouton, Case, ChampTexte, EnTetePage, EtatVide, Niveau, Squelette, Taille,
    TonEtat, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;

use super::modele::{libelle_canal, libelle_statut_remise};
use super::preuve::{DetailEnvoi, DossierDePreuve, Gels};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::date_heure_paris;

#[component]
pub fn PageSuiviEnvois() -> impl IntoView {
    let journal = LocalResource::new(|| async { session::client().journal_envois(None).await });
    let choisi = RwSignal::new(None::<LigneEnvoi>);
    let portee = RwSignal::new(None::<PorteeDossier>);
    let gels_a_relire = RwSignal::new(0_u32);
    // À l'impression d'un dossier de preuve, le reste de l'écran s'efface.
    let masque = move || portee.get().is_some();
    view! {
        <Title text="Suivi des envois"/>
        <div class:sans-impression=masque>
            <EnTetePage
                titre="Suivi des envois".to_string()
                sous_titre="Ce qui est parti, à qui, et ce que cela coûte. Les envois par SMS et e-mail restent simulés tant que les comptes ne sont pas ouverts.".to_string()
            />
            <Bruit/>
            <Budget/>
            <Durees/>
            <RegistreTraitements/>
            <Gels a_relire=gels_a_relire/>
            <Journal choisi=choisi journal=journal/>
            <DetailEnvoi choisi=choisi portee=portee gels_a_relire=gels_a_relire/>
        </div>
        <DossierDePreuve portee=portee/>
    }
}

#[component]
fn Bruit() -> impl IntoView {
    let bruit = LocalResource::new(|| async { session::client().bruit_envois().await });
    view! {
        <section class="ra-section" aria-labelledby="envois-bruit">
            <h2 id="envois-bruit" class="vs-section-titre">"Messages reçus par les familles"</h2>
            {move || match bruit.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| bruit.refetch())/> }.into_any(),
                Some(Ok(b)) if b.natures.is_empty() => view! { <EtatVide titre="Aucun avis sur les 4 dernières semaines."/> }.into_any(),
                Some(Ok(b)) => view! {
                    <p>{format!("Par semaine et par personne : {:.1} envoi(s) en moyenne, {:.1} au plus.", b.moyenne_par_semaine, b.maximum_par_semaine)}</p>
                    <table>
                        <caption>{format!("Avis des {} derniers jours", b.jours)}</caption>
                        <thead><tr><th scope="col">"Avis"</th><th scope="col">"Nombre"</th><th scope="col">"Destinataires"</th><th scope="col">"Lus"</th><th scope="col">"Hors ENT"</th></tr></thead>
                        <tbody>
                            {b.natures.into_iter().map(|n| view! {
                                <tr><th scope="row">{n.libelle}</th><td>{n.avis}</td><td>{n.destinataires}</td><td>{n.lus}</td><td>{n.envois_externes}</td></tr>
                            }).collect_view()}
                        </tbody>
                    </table>
                }.into_any(),
            }}
        </section>
    }
}

#[component]
fn Budget() -> impl IntoView {
    let budget = LocalResource::new(|| async { session::client().budget_envois().await });
    let plafond = RwSignal::new(String::new());
    let ecriture = Ecriture::nouveau(Callback::new(move |_| budget.refetch()));
    Effect::new(move |_| {
        if let Some(Ok(b)) = budget.get() {
            plafond.set(
                b.reglage
                    .sms_mensuel
                    .map(|v| v.to_string())
                    .unwrap_or_default(),
            );
        }
    });
    view! {
        <section class="ra-section" aria-labelledby="envois-budget">
            <h2 id="envois-budget" class="vs-section-titre">"Budget SMS et canaux"</h2>
            <RetourEcriture ecriture=ecriture/>
            {move || match budget.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| budget.refetch())/> }.into_any(),
                Some(Ok(b)) => {
                    let (reserve, alerte_pct) = (b.reglage.reserve_pct, b.reglage.alerte_pct);
                    let suspendus = b.suspendus.clone();
                    view! {
                        <p>{format!("SMS du mois : {} segment(s).", b.consomme)}</p>
                        {b.alerte.then(|| view! { <Alerte niveau=Niveau::Avertissement titre="Le seuil d'alerte du budget SMS est atteint.".to_string()/> })}
                        <div class="ra-actions">
                            <ChampTexte id="envois-plafond" libelle="Plafond mensuel (segments, vide : sans plafond)" valeur=plafond genre="number"/>
                            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                let saisie = plafond.get_untracked();
                                let max = match saisie.trim() {
                                    "" => None,
                                    n => match n.parse::<i32>() {
                                        Ok(v) => Some(v),
                                        Err(_) => {
                                            ecriture.erreur.set(Some("Indiquez un nombre entier de segments, ou laissez vide.".into()));
                                            return;
                                        }
                                    },
                                };
                                ecriture.lancer(async move {
                                    session::client().regler_budget_envois(max, reserve, alerte_pct).await?;
                                    Ok("Budget enregistré.".to_string())
                                });
                            })>"Enregistrer le plafond"</Bouton>
                        </div>
                        <ul class="jvs-liste">
                            {["sms", "email", "push"].into_iter().map(|canal| {
                                let coupe = suspendus.iter().any(|c| c == canal);
                                let action = if coupe { "Rétablir" } else { "Suspendre" };
                                view! {
                                    <li class="jvs-ligne">
                                        <div><strong>{libelle_canal(canal)}</strong></div>
                                        <Badge libelle=if coupe { "Suspendu" } else { "Actif" } ton=if coupe { TonEtat::Mal } else { TonEtat::Ok }/>
                                        <Bouton variante=Variante::Secondaire taille=Taille::Compacte en_cours=ecriture.en_cours
                                            libelle_accessible=format!("{action} : {}", libelle_canal(canal))
                                            on_click=Callback::new(move |_| ecriture.lancer(async move {
                                                session::client().suspendre_canal_envois(canal, !coupe).await?;
                                                Ok("Canal mis à jour.".to_string())
                                            }))
                                        >{action}</Bouton>
                                    </li>
                                }
                            }).collect_view()}
                        </ul>
                    }.into_any()
                }
            }}
        </section>
    }
}

#[component]
fn Durees() -> impl IntoView {
    let durees = LocalResource::new(|| async { session::client().conservation_envois().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| durees.refetch()));
    view! {
        <section class="ra-section" aria-labelledby="envois-durees">
            <h2 id="envois-durees" class="vs-section-titre">"Durées de conservation"</h2>
            <RetourEcriture ecriture=ecriture/>
            {move || match durees.get() {
                None => view! { <Squelette lignes=4 libelle="Chargement…"/> }.into_any(),
                // Le droit de régler la conservation est propre à la direction : sans lui, la section se tait.
                Some(Err(_)) => ().into_any(),
                Some(Ok(c)) => view! { <FormulaireDurees initial=c ecriture=ecriture/> }.into_any(),
            }}
        </section>
    }
}

/// Registre des traitements d'envoi, à reprendre dans le registre de l'établissement (RGPD, article 30).
#[component]
fn RegistreTraitements() -> impl IntoView {
    let registre = LocalResource::new(|| async { session::client().registre_envois().await });
    view! {
        <section class="ra-section" aria-labelledby="envois-registre">
            <h2 id="envois-registre" class="vs-section-titre">"Registre des envois"</h2>
            {move || match registre.get() {
                None => view! { <Squelette lignes=4 libelle="Chargement…"/> }.into_any(),
                // Même droit que le réglage des envois : sans lui, la section se tait.
                Some(Err(_)) => ().into_any(),
                Some(Ok(r)) => view! {
                    <table>
                        <caption>"Données envoyées, prestataire et base"</caption>
                        <thead><tr><th scope="col">"Traitement"</th><th scope="col">"Données"</th><th scope="col">"Prestataire"</th><th scope="col">"Base"</th></tr></thead>
                        <tbody>
                            {r.traitements.into_iter().map(|t| view! {
                                <tr><th scope="row">{t.traitement}</th><td>{t.donnees}</td><td>{t.sous_traitant}</td><td>{t.base}</td></tr>
                            }).collect_view()}
                        </tbody>
                    </table>
                    <details>
                        <summary>{format!("Les {} natures d'avis", r.natures.len())}</summary>
                        <ul>{r.natures.into_iter().map(|(_, titre)| view! { <li>{titre}</li> }).collect_view()}</ul>
                    </details>
                }.into_any(),
            }}
        </section>
    }
}

#[component]
fn FormulaireDurees(initial: ConservationEnvois, ecriture: Ecriture) -> impl IntoView {
    let active = RwSignal::new(initial.purge_active);
    let texte = RwSignal::new(initial.texte_jours.to_string());
    let preuve = RwSignal::new(initial.preuve_jours.to_string());
    let traces = RwSignal::new(initial.metadonnees_jours.to_string());
    let sms = RwSignal::new(initial.sms_entrant_jours.to_string());
    let base = initial.clone();
    let enregistrer = Callback::new(move |_| {
        let jours = |s: RwSignal<String>| s.get_untracked().trim().parse::<i32>().unwrap_or(0);
        let c = ConservationEnvois {
            purge_active: active.get_untracked(),
            texte_jours: jours(texte),
            preuve_jours: jours(preuve),
            metadonnees_jours: jours(traces),
            sms_entrant_jours: jours(sms),
            ..base.clone()
        };
        ecriture.lancer(async move {
            session::client().regler_conservation_envois(&c).await?;
            Ok("Durées enregistrées.".to_string())
        });
    });
    view! {
        <ChampTexte id="duree-texte" libelle="Texte des messages (jours)" valeur=texte genre="number"/>
        <ChampTexte id="duree-preuve" libelle="Messages à valeur de preuve, absences (jours)" valeur=preuve genre="number"/>
        <ChampTexte id="duree-traces" libelle="Qui a été prévenu et quand (jours)" valeur=traces genre="number"/>
        <ChampTexte id="duree-sms" libelle="SMS reçus (jours)" valeur=sms genre="number"/>
        <Case id="duree-active" libelle="J'ai vérifié ces durées : les appliquer chaque jour (effacement définitif)" coche=active/>
        <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=enregistrer>"Enregistrer"</Bouton>
    }
}

#[component]
fn Journal(
    choisi: RwSignal<Option<LigneEnvoi>>,
    journal: LocalResource<Result<Vec<LigneEnvoi>, ent_web_api::ApiError>>,
) -> impl IntoView {
    view! {
        <section class="ra-section" aria-labelledby="envois-journal">
            <h2 id="envois-journal" class="vs-section-titre">"Journal des envois"</h2>
            {move || match journal.get() {
                None => view! { <Squelette lignes=6 libelle="Chargement du journal…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| journal.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun envoi."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <table>
                        <caption>"Les 100 envois les plus récents"</caption>
                        <thead><tr><th scope="col">"Quand"</th><th scope="col">"Avis"</th><th scope="col">"Élève"</th><th scope="col">"Destinataire"</th><th scope="col">"Canal"</th><th scope="col">"État"</th><th scope="col">"Actions"</th></tr></thead>
                        <tbody>{l.into_iter().map(|ligne| ligne_journal(ligne, choisi)).collect_view()}</tbody>
                    </table>
                }.into_any(),
            }}
        </section>
    }
}

fn ligne_journal(l: LigneEnvoi, choisi: RwSignal<Option<LigneEnvoi>>) -> impl IntoView {
    let canal = l.canal.as_deref().map(libelle_canal).unwrap_or("Aucun");
    let detail = l
        .exclusion
        .clone()
        .or_else(|| l.motif.clone())
        .unwrap_or_default();
    let choix = l.clone();
    let accessible = format!("Détail : {} à {}", l.libelle, l.destinataire);
    view! {
        <tr>
            <td>{date_heure_paris(l.cree_le)}</td>
            <td>{l.libelle}</td>
            <td>{l.eleve.unwrap_or_default()}</td>
            <td>{l.destinataire} {l.destination.map(|d| format!(" ({d})"))}</td>
            <td>{canal}</td>
            <td>{libelle_statut_remise(&l.statut)} {(!detail.is_empty()).then(|| format!(" : {}", detail.replace('_', " ")))}</td>
            <td>
                <Bouton variante=Variante::Discret taille=Taille::Compacte libelle_accessible=accessible
                    on_click=Callback::new(move |_| choisi.set(Some(choix.clone())))
                >"Détail"</Bouton>
            </td>
        </tr>
    }
}
