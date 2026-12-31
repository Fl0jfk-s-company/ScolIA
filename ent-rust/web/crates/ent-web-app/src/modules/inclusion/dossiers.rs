//! PAP, PPS et PPRE (socle 35, lot IN2) : besoins signalés, dossiers, versions de mesures, soumission aux signatures.
//! `/web/inclusion/dossiers` (gestion), `/web/inclusion/a-signer` (direction, titulaires, élève), `/web/inclusion/avis`
//! (médecin du cercle de soins). Le serveur juge les droits, les étapes et l'empreinte signée ; aucun diagnostic ici.

use ent_web_api::ApiError;
use ent_web_api::{DossierInclusion, VersionInclusion};
use ent_web_ui::{
    Badge, Bouton, Case, EnTetePage, EtatVide, Selection, Squelette, TonEtat, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::modules::orientation::choix::ChoixEleve;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

fn libelle_piste(p: &str) -> &'static str {
    match p {
        "ppre" => "PPRE",
        "pap" => "PAP",
        "mdph" => "PPS (demande MDPH)",
        _ => "Dossier",
    }
}

fn libelle_etape(e: &str) -> &'static str {
    match e {
        "preparation" => "En préparation",
        "avis" => "Avis du médecin attendu",
        "redaction" => "En rédaction",
        "signature" => "Aux signatures",
        "en_vigueur" => "En vigueur",
        "revision" => "En révision",
        "clos" => "Clos",
        _ => "—",
    }
}

fn libelle_partie(p: &str) -> &'static str {
    match p {
        "chef" => "chef d'établissement",
        "titulaire" => "responsable légal",
        "eleve" => "élève",
        _ => "—",
    }
}

#[component]
pub fn PageDossiersInclusion() -> impl IntoView {
    view! {
        <Title text="PAP, PPS et PPRE"/>
        <EnTetePage
            surtitre="Inclusion".to_string()
            titre="PAP, PPS et PPRE".to_string()
            sous_titre="Besoins signalés, dossiers des élèves et mesures à faire signer.".to_string()
        />
        <Dossiers/>
    }
}

#[component]
fn Dossiers() -> impl IntoView {
    let besoins = LocalResource::new(|| async { session::client().inclusion_besoins().await });
    let dossiers = LocalResource::new(|| async { session::client().inclusion_dossiers().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| {
        besoins.refetch();
        dossiers.refetch();
    }));
    let eleve = RwSignal::new(None::<(Uuid, String)>);
    let piste = RwSignal::new("pap".to_string());
    view! {
        <RetourEcriture ecriture=ecriture/>
        <h2 class="vs-section-titre">"Besoins signalés"</h2>
        {move || match besoins.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| besoins.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Aucun besoin en attente."</p> }.into_any(),
            Some(Ok(l)) => l.into_iter().map(|b| {
                let (id, eleve_id) = (b.id, b.eleve_id);
                let ouvrir = move |p: &'static str| {
                    ecriture.lancer(async move {
                        session::client().inclusion_dossier_ouvrir(eleve_id, p, Some(id)).await?;
                        Ok("Dossier ouvert.".to_string())
                    });
                };
                view! {
                    <p><strong>{format!("{} {}", b.prenom, b.nom)}</strong> " — " {b.texte.clone()}</p>
                    <div class="fgc-actions">
                        <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvrir("pap"))>"Ouvrir un PAP"</Bouton>
                        <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvrir("ppre"))>"Ouvrir un PPRE"</Bouton>
                        <Bouton variante=Variante::Discret on_click=Callback::new(move |_| {
                            ecriture.lancer(async move {
                                session::client().inclusion_besoin_sans_suite(id).await?;
                                Ok("Classé sans suite.".to_string())
                            });
                        })>"Sans suite"</Bouton>
                    </div>
                }
            }).collect_view().into_any(),
        }}
        <details>
            <summary>"Ouvrir un dossier"</summary>
            <ChoixEleve id="inc-eleve".to_string() choisi=eleve/>
            <Selection id="inc-piste" libelle="Type de dossier" valeur=piste options=["pap", "ppre", "mdph"].map(|c| (c.to_string(), libelle_piste(c).to_string())).to_vec()/>
            <div class="fgc-actions">
                <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    let Some((e, _)) = eleve.get_untracked() else {
                        ecriture.erreur.set(Some("Choisissez un élève.".to_string()));
                        return;
                    };
                    let p = piste.get_untracked();
                    ecriture.lancer(async move {
                        session::client().inclusion_dossier_ouvrir(e, &p, None).await?;
                        Ok("Dossier ouvert.".to_string())
                    });
                })>"Ouvrir"</Bouton>
            </div>
        </details>
        <h2 class="vs-section-titre">"Dossiers ouverts"</h2>
        {move || match dossiers.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| dossiers.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun dossier" message="Aucun dossier n'est ouvert."/> }.into_any(),
            Some(Ok(l)) => l.into_iter().map(|d| view! { <Dossier d=d ecriture=ecriture/> }).collect_view().into_any(),
        }}
    }
}

#[component]
fn Dossier(d: DossierInclusion, ecriture: Ecriture) -> impl IntoView {
    let id = d.id;
    let pap = d.piste == "pap";
    let preparation = d.etape == "preparation";
    let redaction_ouverte = matches!(d.etape.as_str(), "redaction" | "en_vigueur" | "revision");
    let en_cours = d
        .versions
        .iter()
        .find(|v| v.abandonnee_le.is_none() && v.en_vigueur_du.is_none())
        .map(|v| (v.id, v.numero, v.soumise_le.is_some()));
    let vigueur = d
        .versions
        .iter()
        .find(|v| v.en_vigueur_du.is_some() && v.en_vigueur_au.is_none())
        .map(|v| (v.id, v.numero));
    let motif = RwSignal::new("besoin_couvert".to_string());
    let motifs = [
        ("besoin_couvert", "Besoin couvert"),
        ("depart", "Départ de l'élève"),
        ("passage_pps", "Passage à un PPS"),
        ("refus", "Refus"),
        ("sans_suite", "Sans suite"),
    ]
    .map(|(c, l)| (c.to_string(), l.to_string()))
    .to_vec();
    view! {
        <details>
            <summary>
                <strong>{format!("{} {}", d.prenom, d.nom)}</strong> " " {libelle_piste(&d.piste)} " "
                <Badge libelle=libelle_etape(&d.etape) ton=TonEtat::Neutre/>
            </summary>
            <crate::modules::suivi_protection::LienPreoccupation origine="inclusion" eleve_id=d.eleve_id reference=id discret=true/>
            {preparation.then(|| view! {
                <div class="fgc-actions">
                    <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                        ecriture.lancer(async move {
                            session::client().inclusion_dossier_avancer(id, pap).await?;
                            Ok(if pap { "Avis demandé au médecin.".to_string() } else { "Rédaction ouverte.".to_string() })
                        });
                    })>{if pap { "Demander l'avis du médecin" } else { "Passer en rédaction" }}</Bouton>
                </div>
            })}
            {vigueur.map(|(v, n)| view! { <Version id=v titre=format!("Version {n} en vigueur") ecriture=ecriture/> })}
            {en_cours.map(|(v, n, soumise)| view! {
                <Version id=v titre=format!("Version {n} {}", if soumise { "aux signatures" } else { "en préparation" }) ecriture=ecriture/>
                <div class="fgc-actions">
                    {(!soumise).then(|| view! {
                        <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                            ecriture.lancer(async move {
                                session::client().inclusion_version_geste(v, true).await?;
                                Ok("Version soumise aux signatures.".to_string())
                            });
                        })>"Soumettre aux signatures"</Bouton>
                    })}
                    <Bouton variante=Variante::Discret en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                        ecriture.lancer(async move {
                            session::client().inclusion_version_geste(v, false).await?;
                            Ok("Version abandonnée.".to_string())
                        });
                    })>"Abandonner cette version"</Bouton>
                </div>
            })}
            {(redaction_ouverte && en_cours.is_none() && d.piste != "mdph").then(|| view! { <NouvelleVersion dossier=id ecriture=ecriture/> })}
            {(vigueur.is_some() && en_cours.is_none() && d.piste != "mdph").then(|| view! {
                <div class="fgc-actions">
                    <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                        ecriture.lancer(async move {
                            session::client().inclusion_dossier_reconduire(id).await?;
                            Ok("Mesures reprises dans une nouvelle version : relisez-la puis soumettez-la aux signatures.".to_string())
                        });
                    })>"Reconduire les mesures"</Bouton>
                </div>
            })}
            <Selection id=format!("inc-motif-{id}") libelle="Motif de clôture" valeur=motif options=motifs/>
            <div class="fgc-actions">
                <Bouton variante=Variante::Discret en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    let m = motif.get_untracked();
                    ecriture.lancer(async move {
                        session::client().inclusion_dossier_clore(id, &m).await?;
                        Ok("Dossier clos.".to_string())
                    });
                })>"Clore le dossier"</Bouton>
            </div>
        </details>
    }
}

#[component]
fn NouvelleVersion(dossier: Uuid, ecriture: Ecriture) -> impl IntoView {
    let catalogue = LocalResource::new(|| async { session::client().catalogue_sante().await });
    let choisis = RwSignal::new(Vec::<String>::new());
    view! {
        <details>
            <summary>"Rédiger les mesures"</summary>
            {move || match catalogue.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement du catalogue…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| catalogue.refetch())/> }.into_any(),
                Some(Ok(c)) => c.amenagements.into_iter().map(|a| {
                    let coche = RwSignal::new(false);
                    let code = a.code.clone();
                    Effect::new(move |_| {
                        let oui = coche.get();
                        choisis.update(|l| {
                            l.retain(|x| x != &code);
                            if oui { l.push(code.clone()); }
                        });
                    });
                    view! { <Case id=format!("inc-{dossier}-{}", a.code) libelle=a.libelle coche=coche/> }
                }).collect_view().into_any(),
            }}
            <div class="fgc-actions">
                <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    let codes = choisis.get_untracked();
                    if codes.is_empty() {
                        ecriture.erreur.set(Some("Cochez au moins une mesure.".to_string()));
                        return;
                    }
                    ecriture.lancer(async move {
                        session::client().inclusion_version_creer(dossier, &codes).await?;
                        Ok("Version créée.".to_string())
                    });
                })>"Créer la version"</Bouton>
            </div>
        </details>
    }
}

#[component]
fn Version(id: Uuid, titre: String, ecriture: Ecriture) -> impl IntoView {
    let version =
        LocalResource::new(move || async move { session::client().inclusion_version(id).await });
    view! {
        <h3 class="vs-sous-titre">{titre}</h3>
        {move || match version.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| version.refetch())/> }.into_any(),
            Some(Ok(v)) => view! { <Contenu v=v ecriture=ecriture/> }.into_any(),
        }}
    }
}

/// Mesures, signatures recueillies et manquantes. La partie du lecteur est choisie par le serveur à la signature.
#[component]
fn Contenu(v: VersionInclusion, ecriture: Ecriture) -> impl IntoView {
    let a_signer = v.soumise_le.is_some() && v.abandonnee_le.is_none() && !v.vous_avez_signe;
    let (id, empreinte) = (v.id, v.empreinte.clone());
    let manquantes = v.parties_manquantes.clone();
    let role = session::use_session()
        .securite
        .with_untracked(|s| s.as_ref().map(|m| m.role.clone()))
        .unwrap_or_default();
    let partie = match role.as_str() {
        "direction" => Some("chef"),
        "parent" => Some("titulaire"),
        "eleve" => Some("eleve"),
        _ => None,
    };
    view! {
        <ul>{v.mesures.iter().map(|m| view! { <li>{m.libelle.clone()}</li> }).collect_view()}</ul>
        <p class="texte-attenue">
            {if v.signatures.is_empty() {
                "Aucune signature pour l'instant.".to_string()
            } else {
                format!("Signé par : {}.", v.signatures.iter().map(|s| libelle_partie(&s.partie)).collect::<Vec<_>>().join(", "))
            }}
            {(!manquantes.is_empty() && v.en_vigueur_du.is_none()).then(|| format!(
                " Attendu : {}.",
                manquantes.iter().map(|p| libelle_partie(p)).collect::<Vec<_>>().join(", ")
            ))}
        </p>
        {partie.filter(|_| a_signer).map(|p| view! {
            <div class="fgc-actions">
                <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    let e = empreinte.clone();
                    ecriture.lancer(async move {
                        session::client().inclusion_version_signer(id, p, &e).await?;
                        Ok("Signature enregistrée.".to_string())
                    });
                })>"J'ai lu ces mesures et je signe"</Bouton>
            </div>
        })}
    }
}

#[component]
pub fn PageASigner() -> impl IntoView {
    let liste = LocalResource::new(|| async { session::client().inclusion_a_signer().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    view! {
        <Title text="Documents à signer"/>
        <EnTetePage
            surtitre="Inclusion".to_string()
            titre="Documents à signer".to_string()
            sous_titre="Les mesures d'accompagnement qui attendent votre signature.".to_string()
        />
        <RetourEcriture ecriture=ecriture/>
        {move || match liste.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Rien à signer" message="Aucun document n'attend votre signature."/> }.into_any(),
            Some(Ok(l)) => l.into_iter().map(|v| view! {
                <section class="fgc-section">
                    <h2 class="vs-section-titre">{format!("{} de {} {} (version {})", libelle_piste(&v.piste), v.prenom, v.nom, v.numero)}</h2>
                    <Contenu v=v ecriture=ecriture/>
                </section>
            }).collect_view().into_any(),
        }}
    }
}

#[component]
pub fn PageAvisInclusion() -> impl IntoView {
    let liste = LocalResource::new(|| async { session::client().inclusion_avis_a_rendre().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    view! {
        <Title text="Avis sur les PAP"/>
        <EnTetePage
            surtitre="Inclusion".to_string()
            titre="Avis sur les PAP".to_string()
            sous_titre="Les demandes d'avis du médecin, sans motif à donner.".to_string()
        />
        <RetourEcriture ecriture=ecriture/>
        {move || match liste.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
            // Le menu propose l'écran à toute la santé ; seul le médecin du cercle de soins est accepté.
            Some(Err(ApiError::Interdit(_))) => view! {
                <EtatVide titre="Réservé au médecin"
                    message="Les avis sur les PAP sont rendus par le médecin du cercle de soins de l'établissement."/>
            }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune demande" message="Aucun avis n'est attendu."/> }.into_any(),
            Some(Ok(l)) => l.into_iter().map(|a| {
                let id = a.dossier_id;
                let rendre = move |sens: &'static str| {
                    ecriture.lancer(async move {
                        session::client().inclusion_avis_rendre(id, sens).await?;
                        Ok("Avis enregistré.".to_string())
                    });
                };
                view! {
                    <p><strong>{format!("{} {}", a.prenom, a.nom)}</strong></p>
                    <div class="fgc-actions">
                        <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| rendre("favorable"))>"Favorable"</Bouton>
                        <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| rendre("defavorable"))>"Défavorable"</Bouton>
                    </div>
                }
            }).collect_view().into_any(),
        }}
    }
}
