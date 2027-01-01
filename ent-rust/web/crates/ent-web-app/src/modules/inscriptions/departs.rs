//! Départs d'élèves (EQ029, EQ034) : fiches à confirmer, puis la liste de ce qui reste à faire.

use ent_web_api::sortie_acces_types::SortieAccesDto;
use ent_web_api::types_inscriptions::{
    DepartConfirmationBody, DepartDto, DepartEcartBody, DepartLigneBody, DepartLigneDto,
    DepartSaisieBody,
};
use ent_web_api::{ApiError, FiltreListeEleves, TransmissionBody};
use ent_web_ui::{
    Alerte, Badge, Bouton, Case, ChampTexte, Niveau, Selection, Squelette, Taille, TonEtat,
    Variante,
};
use leptos::prelude::*;
use leptos::task::spawn_local;
use uuid::Uuid;

use super::message_echec;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::{aujourdhui, date_heure_paris};

/// Motifs de sortie proposés (le décès a son propre parcours).
pub const MOTIFS: [(&str, &str); 9] = [
    ("changement_etablissement", "Changement d'établissement"),
    ("demenagement", "Déménagement"),
    ("fin_de_cycle", "Fin de cycle"),
    ("fin_obligation", "Fin de l'obligation scolaire"),
    ("instruction_famille", "Instruction dans la famille"),
    ("etranger", "Départ à l'étranger"),
    ("abandon", "Abandon"),
    ("exclusion_definitive", "Exclusion définitive"),
    ("autre", "Autre"),
];

#[component]
pub fn SectionDeparts() -> impl IntoView {
    let departs = LocalResource::new(|| async { session::client().departs().await });
    // État des accès après la sortie ; sans le droit de le lire, la ligne n'apparaît pas.
    let acces = LocalResource::new(|| async {
        session::client()
            .sorties_acces()
            .await
            .map(|v| v.sorties)
            .unwrap_or_default()
    });
    let recharger = Callback::new(move |_| departs.refetch());
    view! {
        {move || match departs.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement des départs…"/> }.into_any(),
            // Sans le droit de sortie d'élèves, la section n'apparaît pas.
            Some(Err(ApiError::Interdit(_))) => ().into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=recharger/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <DepartsDUneClasse recharger=recharger/> }.into_any(),
            Some(Ok(l)) => view! {
                <DepartsDUneClasse recharger=recharger/>
                <section aria-labelledby="ins-departs" class="pile">
                    <h2 id="ins-departs">"Départs"</h2>
                    {l.into_iter().map(|d| {
                        if d.statut == "prepare" {
                            view! { <FicheAConfirmer depart=d recharger=recharger/> }.into_any()
                        } else {
                            let id = d.eleve_id;
                            let etat = move || {
                                acces.get().and_then(|l| {
                                    l.iter().find(|s| s.eleve_id == id).map(phrase_acces)
                                })
                            };
                            view! {
                                <div class="pile">
                                    <TransmissionDossier depart_id=d.id accueil=d.etablissement_accueil.clone()/>
                                    <FicheSuivie depart=d recharger=recharger/>
                                    {move || etat().map(|e| view! {
                                        <p class="texte-attenue">
                                            {e}" "<a href="/web/conservation/sorties">"Changer les dates"</a>
                                        </p>
                                    })}
                                </div>
                            }.into_any()
                        }
                    }).collect_view()}
                </section>
            }.into_any(),
        }}
    }
}

fn motifs_options() -> Vec<(String, String)> {
    MOTIFS
        .iter()
        .map(|(k, l)| (k.to_string(), l.to_string()))
        .collect()
}

/// Départs de fin d'année ou de fin de cycle : toute une classe d'un coup, à confirmer ensuite
/// fiche par fiche.
#[component]
fn DepartsDUneClasse(recharger: Callback<()>) -> impl IntoView {
    let classes = LocalResource::new(|| async {
        session::client()
            .classes(aujourdhui())
            .await
            .unwrap_or_default()
    });
    let classe = RwSignal::new(String::new());
    let date = RwSignal::new(String::new());
    let motif = RwSignal::new("fin_de_cycle".to_string());
    let bilan = RwSignal::new(None::<String>);
    let erreur = RwSignal::new(None::<String>);
    let preparer = Callback::new(move |_| {
        let code = classe.get_untracked();
        let Ok(date_depart) = date.get_untracked().parse::<chrono::NaiveDate>() else {
            return erreur.set(Some("Indiquez la date de départ.".into()));
        };
        if code.is_empty() {
            return erreur.set(Some("Choisissez une classe.".into()));
        }
        erreur.set(None);
        bilan.set(None);
        let motif = motif.get_untracked();
        spawn_local(async move {
            let filtre = FiltreListeEleves {
                classe: code,
                statut: "actif".into(),
                limite: 200,
                ..Default::default()
            };
            let eleves = match session::client().eleves_liste(&filtre).await {
                Ok(l) => l.eleves,
                Err(e) => return erreur.set(Some(message_echec(e))),
            };
            let (mut faits, mut echecs) = (0, Vec::new());
            for e in eleves {
                let b = DepartSaisieBody {
                    eleve_id: e.id,
                    date_depart,
                    motif: Some(motif.clone()),
                };
                match session::client().saisir_depart(&b).await {
                    Ok(()) => faits += 1,
                    Err(_) => echecs.push(format!("{} {}", e.prenom, e.nom)),
                }
            }
            let mut texte = format!("{faits} fiche(s) de départ à confirmer.");
            if !echecs.is_empty() {
                texte.push_str(&format!(" Non préparées : {}.", echecs.join(", ")));
            }
            bilan.set(Some(texte));
            recharger.run(());
        })
    });
    view! {
        <details class="pile">
            <summary>"Préparer les départs d'une classe"</summary>
            {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            {move || bilan.get().map(|m| view! { <Alerte niveau=Niveau::Info titre=m/> })}
            {move || {
                let mut o = vec![(String::new(), "Choisir une classe".to_string())];
                o.extend(classes.get().unwrap_or_default().into_iter().map(|c| (c.code.clone(), c.code)));
                view! { <Selection id="dep-classe" libelle="Classe" valeur=classe options=o/> }
            }}
            <ChampTexte id="dep-date" libelle="Dernier jour" genre="date" valeur=date/>
            <Selection id="dep-motif" libelle="Motif" valeur=motif options={motifs_options()}/>
            <p><Bouton variante=Variante::Secondaire on_click=preparer>"Préparer les fiches"</Bouton></p>
        </details>
    }
}

/// Une phrase sur les accès d'un élève parti.
fn phrase_acces(s: &SortieAccesDto) -> String {
    if s.compte_ferme {
        format!("{} : compte de l'élève fermé.", s.eleve)
    } else {
        format!(
            "{} : compte de l'élève ouvert jusqu'au {}.",
            s.eleve,
            s.compte_ferme_le.format("%d/%m/%Y")
        )
    }
}

fn titre(d: &DepartDto) -> String {
    let classe = d.classe.as_deref().unwrap_or("sans classe");
    format!(
        "{} ({classe}) — départ le {}",
        d.eleve,
        d.date_depart.format("%d/%m/%Y")
    )
}

#[component]
fn FicheAConfirmer(depart: DepartDto, recharger: Callback<()>) -> impl IntoView {
    let id = depart.id;
    let date = RwSignal::new(depart.date_depart.to_string());
    let motif = RwSignal::new("changement_etablissement".to_string());
    let accueil = RwSignal::new(depart.etablissement_accueil.clone().unwrap_or_default());
    let ecart = RwSignal::new(String::new());
    let accord = RwSignal::new(false);
    let sans_accord = RwSignal::new(String::new());
    let partagee = depart.autorite_partagee;
    let erreur = RwSignal::new(None::<String>);
    let confirmer = Callback::new(move |_| {
        let Ok(date_depart) = date.get_untracked().parse() else {
            erreur.set(Some("Indiquez la date du départ.".into()));
            return;
        };
        let a = accueil.get_untracked();
        let b = DepartConfirmationBody {
            date_depart,
            motif_code: motif.get_untracked(),
            etablissement_accueil: (!a.trim().is_empty()).then_some(a),
            accord_autre_titulaire: accord.get_untracked(),
            motif_sans_accord: Some(sans_accord.get_untracked()).filter(|m| !m.trim().is_empty()),
        };
        spawn_local(async move {
            match session::client().confirmer_depart(id, &b).await {
                Ok(()) => recharger.run(()),
                Err(e) => erreur.set(Some(message_echec(e))),
            }
        })
    });
    let ecarter = Callback::new(move |_| {
        let b = DepartEcartBody {
            motif: ecart.get_untracked(),
        };
        spawn_local(async move {
            match session::client().ecarter_depart(id, &b).await {
                Ok(()) => recharger.run(()),
                Err(e) => erreur.set(Some(message_echec(e))),
            }
        })
    });
    let options: Vec<(String, String)> = MOTIFS
        .iter()
        .map(|(c, l)| (c.to_string(), l.to_string()))
        .collect();
    let source = if depart.source == "famille" {
        "Annoncé par la famille"
    } else {
        "Saisi par le secrétariat"
    };
    view! {
        <article class="carte pile" aria-label=titre(&depart)>
            <h3>{titre(&depart)}</h3>
            <p>
                <Badge libelle="À confirmer" ton=TonEtat::Avertissement/>
                {format!(" {source}")}
                {depart.motif.clone().map(|m| format!(" : « {m} »"))}
            </p>
            {depart.annonce_par.clone().map(|n| view! { <p class="texte-attenue">{format!("Annoncé par {n}.")}</p> })}
            {depart.date_annoncee.filter(|d| *d != depart.date_depart).map(|d| view! {
                <p class="texte-attenue">
                    {format!("La famille avait annoncé le {}", d.format("%d/%m/%Y"))}
                    {depart.motif_annonce.clone().map(|m| format!(" : « {m} »"))}
                </p>
            })}
            {depart.responsable_ecarte.then(|| view! {
                <p class="texte-attenue">"Un responsable ne doit pas être contacté : voir la direction."</p>
            })}
            {partagee.then(|| view! {
                <p class="texte-attenue">"Autorité parentale partagée."</p>
                <Case id=format!("dep-accord-{id}") libelle="Accord de l'autre titulaire vérifié" coche=accord/>
                <ChampTexte id=format!("dep-sans-accord-{id}") libelle="Sinon, pourquoi l'accord manque" valeur=sans_accord/>
            })}
            {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            <ChampTexte id=format!("dep-date-{id}") libelle="Date de sortie" valeur=date genre="date" requis=true/>
            <Selection id=format!("dep-motif-{id}") libelle="Motif" valeur=motif options=options/>
            <ChampTexte id=format!("dep-accueil-{id}") libelle="Établissement d'accueil" valeur=accueil/>
            <Bouton variante=Variante::Primaire on_click=confirmer>"Confirmer le départ"</Bouton>
            <details>
                <summary>"Écarter cette fiche"</summary>
                <ChampTexte id=format!("dep-ecart-{id}") libelle="Motif" valeur=ecart requis=true/>
                <Bouton variante=Variante::Secondaire on_click=ecarter>"Écarter"</Bouton>
            </details>
        </article>
    }
}

/// Reste-t-il quelque chose à faire sur la fiche ?
pub fn restantes(lignes: &[DepartLigneDto]) -> usize {
    lignes.iter().filter(|l| l.statut == "a_faire").count()
}

#[component]
fn CertificatRadiation(eleve_id: Uuid) -> impl IntoView {
    let lien = RwSignal::new(None::<(String, String)>);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| ()));
    let produire = Callback::new(move |_| {
        lien.set(None);
        ecriture.lancer(async move {
            let a = session::client().certificat_radiation(eleve_id).await?;
            lien.set(Some((
                format!("data:application/pdf;base64,{}", a.pdf_base64),
                a.nom,
            )));
            Ok(if a.depose {
                "Certificat émis et déposé dans l'espace de la famille.".to_string()
            } else {
                "Certificat émis : imprimez-le ou envoyez-le à la famille.".to_string()
            })
        });
    });
    view! {
        <RetourEcriture ecriture=ecriture/>
        <p><Bouton variante=Variante::Secondaire taille=Taille::Compacte en_cours=ecriture.en_cours on_click=produire>"Certificat de radiation (PDF)"</Bouton></p>
        {move || lien.get().map(|(href, nom)| view! { <p><a href=href download=nom.clone()>{format!("Enregistrer {nom}")}</a></p> })}
    }
}

#[component]
fn FicheSuivie(depart: DepartDto, recharger: Callback<()>) -> impl IntoView {
    let id = depart.id;
    let n = restantes(&depart.lignes);
    let resume = if n == 0 {
        "Départ bouclé".to_string()
    } else {
        format!("{n} point(s) à faire")
    };
    view! {
        <details class="carte pile">
            <summary>{format!("{} — {resume}", titre(&depart))}</summary>
            <p><a href=format!("/web/eleves/{}", depart.eleve_id)>"Fiche de l'élève"</a></p>
            <CertificatRadiation eleve_id=depart.eleve_id/>
            <ul class="pile">
                {depart.lignes.into_iter().map(|l| view! { <Ligne depart=id ligne=l recharger=recharger/> }).collect_view()}
            </ul>
        </details>
    }
}

#[component]
fn Ligne(depart: Uuid, ligne: DepartLigneDto, recharger: Callback<()>) -> impl IntoView {
    let motif = RwSignal::new(ligne.motif.clone().unwrap_or_default());
    let erreur = RwSignal::new(None::<String>);
    let code = StoredValue::new(ligne.code.clone());
    let poser = move |statut: &'static str| {
        let m = motif.get_untracked();
        let b = DepartLigneBody {
            statut: statut.into(),
            motif: (!m.trim().is_empty()).then_some(m),
        };
        spawn_local(async move {
            match session::client()
                .cocher_depart(depart, &code.get_value(), &b)
                .await
            {
                Ok(()) => recharger.run(()),
                Err(e) => erreur.set(Some(message_echec(e))),
            }
        })
    };
    let (libelle_etat, ton) = match ligne.statut.as_str() {
        "fait" => ("Fait", TonEtat::Ok),
        "sans_objet" => ("Sans objet", TonEtat::Neutre),
        _ => ("À faire", TonEtat::Avertissement),
    };
    view! {
        <li class="pile">
            <span>
                <strong>{ligne.libelle.clone()}</strong>" "
                <Badge libelle=libelle_etat ton=ton/>
                {ligne.detail.clone().map(|d| format!(" {d}"))}
            </span>
            {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            <span>
                <Bouton taille=Taille::Compacte variante=Variante::Secondaire on_click=Callback::new(move |_| poser("fait"))>"Fait"</Bouton>
                <Bouton taille=Taille::Compacte variante=Variante::Secondaire on_click=Callback::new(move |_| poser("a_faire"))>"À faire"</Bouton>
            </span>
            <details>
                <summary>"Sans objet"</summary>
                <ChampTexte id=format!("dep-so-{depart}-{}", ligne.code) libelle="Motif" valeur=motif requis=true/>
                <Bouton taille=Taille::Compacte variante=Variante::Secondaire on_click=Callback::new(move |_| poser("sans_objet"))>"Marquer sans objet"</Bouton>
            </details>
        </li>
    }
}

/// INS-74 : transmettre le dossier scolaire (liste fermée, lien court ou papier) et garder le bordereau.
#[component]
fn TransmissionDossier(depart_id: Uuid, accueil: Option<String>) -> impl IntoView {
    let documents =
        LocalResource::new(
            move || async move { session::client().depart_documents(depart_id).await },
        );
    let envois = LocalResource::new(move || async move {
        session::client().depart_transmissions(depart_id).await
    });
    let destinataire = RwSignal::new(accueil.unwrap_or_default());
    let email = RwSignal::new(String::new());
    let mode = RwSignal::new("lien".to_string());
    let choisis = RwSignal::new(Vec::<Uuid>::new());
    let ecriture = Ecriture::nouveau(Callback::new(move |_| {
        choisis.set(Vec::new());
        envois.refetch();
    }));
    let transmettre = move |_| {
        ecriture.lancer(async move {
            session::client()
                .depart_transmettre(
                    depart_id,
                    &TransmissionBody {
                        destinataire: destinataire.get_untracked(),
                        email: Some(email.get_untracked()),
                        mode: mode.get_untracked(),
                        documents: choisis.get_untracked(),
                    },
                )
                .await?;
            Ok("Bordereau enregistré ; la famille est informée.".to_string())
        });
    };
    view! {
        <details class="pile">
            <summary>"Transmettre le dossier scolaire"</summary>
            {move || match envois.get() {
                Some(Ok(l)) => l.into_iter().map(|t| {
                    let suite = match (t.mode.as_str(), t.consultee_le) {
                        ("papier", _) => "envoi papier".to_string(),
                        (_, Some(d)) => format!("lien ouvert le {}", date_heure_paris(d)),
                        _ => "lien pas encore ouvert".to_string(),
                    };
                    let fin = if t.mode != "papier" && !t.ouvert { ", lien fermé ou expiré" } else { "" };
                    let id = t.id;
                    let fermer = Callback::new(move |_| {
                        ecriture.lancer(async move {
                            session::client().depart_fermer_lien(depart_id, id).await?;
                            Ok("Lien fermé : il n'ouvre plus rien.".to_string())
                        });
                    });
                    view! {
                        <p>{format!("{} : {} document(s) à {} ({suite}{fin}) : {}", date_heure_paris(t.cree_le), t.titres.len(), t.destinataire, t.titres.join(", "))}</p>
                        {t.ouvert.then(|| view! {
                            <Bouton variante=Variante::Discret on_click=fermer>"Fermer le lien"</Bouton>
                        })}
                    }
                }).collect_view().into_any(),
                Some(Err(e)) => view! { <Alerte niveau=Niveau::Erreur titre=e.message_utilisateur()/> }.into_any(),
                None => ().into_any(),
            }}
            {move || match documents.get() {
                Some(Ok(l)) if l.is_empty() => view! { <p>"Aucun document de scolarité à transmettre dans le coffre de cet élève."</p> }.into_any(),
                Some(Ok(l)) => l.into_iter().map(|d| {
                    let id = d.id;
                    view! {
                        <label class="ui-case">
                            <input type="checkbox" prop:checked=move || choisis.get().contains(&id) on:change=move |_| choisis.update(|c| {
                                if let Some(i) = c.iter().position(|x| *x == id) { c.remove(i); } else { c.push(id); }
                            })/>
                            <span>{d.titre}</span>
                        </label>
                    }
                }).collect_view().into_any(),
                Some(Err(e)) => view! { <Alerte niveau=Niveau::Erreur titre=e.message_utilisateur()/> }.into_any(),
                None => view! { <Squelette lignes=2 libelle="Chargement des documents…"/> }.into_any(),
            }}
            <ChampTexte id=format!("dt-dest-{depart_id}") libelle="Établissement destinataire" valeur=destinataire/>
            <Selection id=format!("dt-mode-{depart_id}") libelle="Envoi" valeur=mode options=vec![
                ("lien".to_string(), "Lien sécurisé valable 7 jours".to_string()),
                ("papier".to_string(), "Sur papier (bordereau seul)".to_string()),
            ]/>
            <ChampTexte id=format!("dt-mail-{depart_id}") libelle="Adresse e-mail de l'établissement" valeur=email genre="email"/>
            <RetourEcriture ecriture=ecriture/>
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(transmettre)>"Transmettre"</Bouton>
        </details>
    }
}
