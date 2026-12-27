//! Effacement, gel, archives et droits (socle 13, lot D7) ; sanction prononcée hors ScolIA (lot D13).
//!
//! | Écran | Adresse | Qui |
//! |---|---|---|
//! | Tableau de l'effacement, demandes, gels, fin de scolarité, attestation | `/web/discipline/effacement` | `discipline.effacement.gerer` (décider : direction) |
//! | Droit d'accès : extraction, journal des accès, archive | `/web/discipline/droits-acces` | `discipline.dossier.extraire`, `discipline.archives.consulter` |
//! | Sanction prononcée hors ScolIA | `/web/discipline/sanctions-enregistrees` | `sanctions.prononcer` (direction) |
//! | Contestations des faits d'une procédure | `/web/discipline/procedures/:id/contestations` | `discipline.procedures.engager` |
//! | Demander l'effacement, contester des faits | `/web/discipline/mon-effacement` | responsable légal, élève |
//!
//! Règles d'écran : le serveur décide des droits, délais et listes fermées, l'écran affiche ses refus tels quels ;
//! tout geste irréversible demande une confirmation ; une lecture tracée (extraction, journal, archive) n'est lancée
//! que sur demande, jamais à l'ouverture de la page.

use super::ReserveDirection;
use std::collections::HashMap;

use chrono::NaiveDate;
use ent_types::discipline_d3::ProcedureFamilleDto;
use ent_web_api::discipline_effacement::*;
use ent_web_api::Enfant;
use ent_web_ui::{
    AccesRefuse, Alerte, Badge, Bouton, ChampTexte, Confirmation, EnTetePage, EtatVide, Niveau,
    Selection, Squelette, TonEtat, Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos_meta::Title;
use leptos_router::hooks::use_params_map;
use uuid::Uuid;

use crate::composants_metier::recherche_eleve::RechercheEleve;
use crate::noyau::coquille::use_droits;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::telechargement::enregistrer_telechargement;
use crate::noyau::temps::{date_heure_paris, date_longue};

// ═══════════════════════════════════ Libellés et aides ═══════════════════════════════════

const CATEGORIES: &[(&str, &str)] = &[
    ("avertissement", "Avertissement"),
    ("blame", "Blâme"),
    ("responsabilisation", "Mesure de responsabilisation"),
    ("exclusion_classe", "Exclusion temporaire de la classe"),
    (
        "exclusion_etablissement",
        "Exclusion temporaire de l'établissement",
    ),
    (
        "exclusion_service",
        "Exclusion temporaire d'un service annexe",
    ),
    (
        "exclusion_definitive",
        "Exclusion définitive de l'établissement",
    ),
    (
        "exclusion_definitive_service",
        "Exclusion définitive d'un service annexe",
    ),
];
const MOTIFS_GEL: &[(&str, &str)] = &[
    ("recours", "Recours administratif en cours"),
    ("contentieux", "Contentieux en cours"),
    ("requisition", "Réquisition judiciaire"),
    ("autre", "Autre motif (motivé)"),
];
const MOTIFS_CONSULTATION: &[(&str, &str)] = &[
    ("contentieux", "Contentieux ou recours"),
    ("requisition", "Réquisition judiciaire"),
    ("droit_acces", "Demande d'accès de la personne"),
    (
        "controle_dpo",
        "Contrôle du délégué à la protection des données",
    ),
];
const QUALITES: &[(&str, &str)] = &[
    ("eleve_majeur", "Élève majeur"),
    ("titulaire", "Titulaire de l'autorité parentale"),
];

fn libelle(liste: &[(&str, &str)], code: &str) -> String {
    liste
        .iter()
        .find(|(c, _)| *c == code)
        .map(|(_, l)| l.to_string())
        .unwrap_or_else(|| code.replace('_', " "))
}

fn options(liste: &[(&str, &str)]) -> Vec<(String, String)> {
    liste
        .iter()
        .map(|(c, l)| (c.to_string(), l.to_string()))
        .collect()
}

fn date_saisie(t: &str) -> Option<NaiveDate> {
    t.trim().parse().ok()
}

fn texte_facultatif(t: &str) -> Option<String> {
    let t = t.trim();
    (!t.is_empty()).then(|| t.to_string())
}

fn nom_de(noms: &HashMap<Uuid, String>, id: Uuid) -> String {
    noms.get(&id)
        .cloned()
        .unwrap_or_else(|| "Élève".to_string())
}

/// Noms des élèves par paquets ; un échec n'est pas une erreur d'écran (« Élève »).
async fn noms_eleves(mut ids: Vec<Uuid>) -> HashMap<Uuid, String> {
    ids.sort();
    ids.dedup();
    let mut noms = HashMap::new();
    for paquet in ids.chunks(40) {
        if let Ok(l) = session::client().messagerie_libelles_eleves(paquet).await {
            for e in l {
                noms.insert(e.id, e.label);
            }
        }
    }
    noms
}

fn telecharger(nom: &str, mime: &str, contenu: &str, ecriture: Ecriture) {
    match enregistrer_telechargement(nom, mime, contenu.as_bytes()) {
        Ok(()) => ecriture.annonce.set(format!("Fichier {nom} enregistré.")),
        Err(m) => ecriture.erreur.set(Some(m)),
    }
}

fn etat_demande(d: &DemandeEffacementDto) -> String {
    match d.decision.as_deref() {
        None => format!(
            "En attente · réponse due le {} (sans réponse, la demande est acceptée)",
            date_longue(d.reponse_due_le)
        ),
        Some("refusee") => format!("Refusée : {}", d.decision_motif.clone().unwrap_or_default()),
        Some(decision) => {
            let base = if decision == "acceptee_silence" {
                "Acceptée par le silence"
            } else {
                "Acceptée"
            };
            match d.executee_le {
                Some(le) => format!(
                    "{base} · exécutée le {} ({} sanction(s) effacée(s))",
                    date_heure_paris(le),
                    d.sanctions_effacees.unwrap_or(0)
                ),
                None => format!("{base} · en attente d'exécution (un gel peut la retenir)"),
            }
        }
    }
}

// ═══════════════════════════════════ Tableau de l'effacement ═══════════════════════════════════

#[component]
pub fn PageEffacement() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let jusqu = RwSignal::new(String::new());
    let tableau = LocalResource::new(move || {
        let _ = version.get();
        let borne = date_saisie(&jusqu.get());
        async move {
            let t = session::client()
                .discipline_tableau_effacement(borne)
                .await?;
            let ids = t
                .a_venir
                .iter()
                .map(|a| a.eleve_id)
                .chain(t.demandes_ouvertes.iter().map(|d| d.eleve_id))
                .chain(t.gels_actifs.iter().map(|g| g.eleve_id))
                .collect();
            let noms = noms_eleves(ids).await;
            Ok::<_, ent_web_api::ApiError>((t, noms))
        }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let eleve = RwSignal::new(None::<(Uuid, String)>);
    view! {
        <Title text="Effacement et gels"/>
        <EnTetePage
            surtitre="Discipline".to_string()
            titre="Effacement et gels".to_string()
            sous_titre="Ce qui va s'effacer, les demandes des familles et les dossiers gelés.".to_string()
        />
        <RetourEcriture ecriture=ecriture/>
        <ChampTexte id="eff-borne" libelle="Effacements à venir jusqu'au (90 jours par défaut)" valeur=jusqu genre="date"/>
        {move || match tableau.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement du tableau…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| tableau.refetch())/>
            }.into_any(),
            Some(Ok((t, noms))) => view! { <Tableau t=t noms=noms ecriture=ecriture/> }.into_any(),
        }}
        <section aria-labelledby="eff-geste">
            <h2 id="eff-geste" class="dis-titre-section">"Agir sur le dossier d'un élève"</h2>
            <RechercheEleve id="eff-eleve" libelle="Élève" on_choisir=Callback::new(move |e| eleve.set(Some(e)))/>
            {move || eleve.get().map(|(id, nom)| view! { <GestesEleve eleve=id nom=nom ecriture=ecriture/> })}
        </section>
    }
}

#[component]
fn Tableau(
    t: TableauEffacementDto,
    noms: HashMap<Uuid, String>,
    ecriture: Ecriture,
) -> impl IntoView {
    let a_revoir = t.gels_a_revoir;
    let demandes: Vec<_> = t
        .demandes_ouvertes
        .into_iter()
        .map(|d| (nom_de(&noms, d.eleve_id), d))
        .collect();
    let gels: Vec<_> = t
        .gels_actifs
        .into_iter()
        .map(|g| (nom_de(&noms, g.eleve_id), g))
        .collect();
    view! {
        {(a_revoir > 0).then(|| view! {
            <Alerte niveau=Niveau::Avertissement titre=format!("{a_revoir} gel(s) à revoir")/>
        })}
        <section aria-labelledby="eff-demandes">
            <h2 id="eff-demandes" class="dis-titre-section">"Demandes d'effacement ouvertes"</h2>
            {if demandes.is_empty() {
                view! { <EtatVide titre="Aucune demande" message="Aucune demande n'attend de réponse ni d'exécution."/> }.into_any()
            } else {
                view! {
                    <ul class="dis-personnes">
                        {demandes.into_iter().map(|(nom, d)| view! { <LigneDemande d=d nom=nom ecriture=ecriture/> }).collect_view()}
                    </ul>
                }.into_any()
            }}
        </section>
        <section aria-labelledby="eff-gels">
            <h2 id="eff-gels" class="dis-titre-section">"Dossiers gelés"</h2>
            {if gels.is_empty() {
                view! { <EtatVide titre="Aucun gel" message="Aucun dossier n'est gelé."/> }.into_any()
            } else {
                view! {
                    <ul class="dis-personnes">
                        {gels.into_iter().map(|(nom, g)| view! { <LigneGel g=g nom=nom ecriture=ecriture/> }).collect_view()}
                    </ul>
                }.into_any()
            }}
        </section>
        <section aria-labelledby="eff-avenir">
            <h2 id="eff-avenir" class="dis-titre-section">"Effacements à venir"</h2>
            {if t.a_venir.is_empty() {
                view! { <EtatVide titre="Rien à venir" message="Aucune sanction ne s'efface sur la période."/> }.into_any()
            } else {
                view! {
                    <ul class="dis-personnes">
                        {t.a_venir.iter().map(|a| view! {
                            <li class="dis-personne">
                                <strong>{format!("{} · {}", nom_de(&noms, a.eleve_id), libelle(CATEGORIES, &a.categorie))}</strong>
                                <p class="texte-attenue">{format!(
                                    "Décidée le {} · s'efface le {}",
                                    date_longue(a.decision_le),
                                    a.efface_prevu_le.map(date_longue).unwrap_or_else(|| "—".to_string()),
                                )}</p>
                                {a.gele.then(|| view! { <Badge libelle="Retenue par un gel" ton=TonEtat::Avertissement/> })}
                            </li>
                        }).collect_view()}
                    </ul>
                }.into_any()
            }}
        </section>
        <section aria-labelledby="eff-faits">
            <h2 id="eff-faits" class="dis-titre-section">"Effacements faits"</h2>
            {if t.faits.is_empty() {
                view! { <EtatVide titre="Aucun effacement" message="Aucune sanction n'a encore été effacée."/> }.into_any()
            } else {
                view! {
                    <ul class="dis-personnes">
                        {t.faits.into_iter().map(|f| view! { <LigneFait f=f ecriture=ecriture/> }).collect_view()}
                    </ul>
                }.into_any()
            }}
        </section>
    }
}

#[component]
fn LigneDemande(d: DemandeEffacementDto, nom: String, ecriture: Ecriture) -> impl IntoView {
    let id = d.id;
    let motif = RwSignal::new(String::new());
    let accepter = RwSignal::new(false);
    let refuser = RwSignal::new(false);
    let en_attente = d.decision.is_none();
    let decider = move |oui: bool| {
        let m = texte_facultatif(&motif.get_untracked()).filter(|_| !oui);
        ecriture.lancer(async move {
            session::client()
                .discipline_decider_effacement(id, oui, m.as_deref())
                .await
                .map(|_| {
                    if oui {
                        "Demande acceptée.".to_string()
                    } else {
                        "Demande refusée.".to_string()
                    }
                })
        });
    };
    let nom_conf = nom.clone();
    view! {
        <li class="dis-personne" aria-label=format!("Demande de {nom}")>
            <strong>{nom.clone()}</strong>
            <p class="texte-attenue">{format!(
                "{} · reçue le {}{}",
                libelle(QUALITES, &d.qualite),
                date_longue(d.demandee_le),
                d.nouvel_etablissement.clone().map(|e| format!(" · part vers {e}")).unwrap_or_default(),
            )}</p>
            <p>{etat_demande(&d)}</p>
            <ReserveDirection>
            {en_attente.then(|| view! {
                <ZoneTexte id=format!("eff-motif-{id}") libelle="Motif du refus (obligatoire pour refuser, 20 caractères au moins)" valeur=motif/>
                <div class="dis-actions">
                    <Bouton variante=Variante::Primaire on_click=Callback::new(move |_| accepter.set(true))>"Accepter"</Bouton>
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
                        if motif.get_untracked().trim().is_empty() {
                            ecriture.erreur.set(Some("Motivez le refus.".into()));
                        } else {
                            refuser.set(true);
                        }
                    })>"Refuser"</Bouton>
                </div>
                <Confirmation
                    ouvert=accepter
                    id=format!("eff-acc-{id}")
                    titre="Accepter la demande d'effacement"
                    message=format!("Les sanctions de {nom_conf} seront effacées de son dossier, sauf l'exclusion définitive. C'est irréversible.")
                    libelle_confirmer="Accepter et effacer"
                    danger=true
                    on_confirmer=Callback::new(move |_| decider(true))
                />
                <Confirmation
                    ouvert=refuser
                    id=format!("eff-ref-{id}")
                    titre="Refuser la demande"
                    message="La décision et son motif sont définitifs et communiqués à la famille."
                    libelle_confirmer="Refuser la demande"
                    on_confirmer=Callback::new(move |_| decider(false))
                />
            })}
            </ReserveDirection>
        </li>
    }
}

#[component]
fn LigneGel(g: GelDto, nom: String, ecriture: Ecriture) -> impl IntoView {
    let id = g.id;
    let revue = RwSignal::new(String::new());
    let motif = RwSignal::new(String::new());
    let lever = RwSignal::new(false);
    let nom_conf = nom.clone();
    view! {
        <li class="dis-personne" aria-label=format!("Gel de {nom}")>
            <strong>{format!("{nom} · {}", libelle(MOTIFS_GEL, &g.motif_code))}</strong>
            {g.reference.clone().map(|r| view! { <p>{format!("Référence : {r}")}</p> })}
            <p>{g.motivation.clone()}</p>
            <p class="texte-attenue">{format!(
                "Depuis le {} · à revoir avant le {}",
                date_longue(g.debut),
                date_longue(g.revue_le),
            )}</p>
            <ReserveDirection>
            <ChampTexte id=format!("gel-revue-{id}") libelle="Prochaine revue (12 mois au plus)" valeur=revue genre="date"/>
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
                let Some(le) = date_saisie(&revue.get_untracked()) else {
                    ecriture.erreur.set(Some("Choisissez la date de la prochaine revue.".into()));
                    return;
                };
                ecriture.lancer(async move {
                    session::client().discipline_revoir_gel(id, le).await
                        .map(|_| "Revue enregistrée.".to_string())
                });
            })>"Reporter la revue"</Bouton>
            <ZoneTexte id=format!("gel-lever-{id}") libelle="Motif de la levée (20 caractères au moins)" valeur=motif/>
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
                if motif.get_untracked().trim().is_empty() {
                    ecriture.erreur.set(Some("Motivez la levée.".into()));
                } else {
                    lever.set(true);
                }
            })>"Lever le gel"</Bouton>
            <Confirmation
                ouvert=lever
                id=format!("gel-conf-{id}")
                titre="Lever le gel"
                message=format!("Les effacements et les purges de {nom_conf} retenus par ce gel reprendront. Une levée ne s'annule pas.")
                libelle_confirmer="Lever le gel"
                danger=true
                on_confirmer=Callback::new(move |_| {
                    let m = motif.get_untracked().trim().to_string();
                    ecriture.lancer(async move {
                        session::client().discipline_lever_gel(id, &m).await
                            .map(|_| "Gel levé.".to_string())
                    });
                })
            />
            </ReserveDirection>
        </li>
    }
}

#[component]
fn LigneFait(f: EffacementFaitDto, ecriture: Ecriture) -> impl IntoView {
    let sanction = f.sanction_id;
    let attestation = RwSignal::new(None::<AttestationEffacementDto>);
    let motif = match f.motif.as_str() {
        "delai_reglementaire" => "délai réglementaire",
        "rejeu" => "rejeu après restauration",
        "demande" => "demande au changement d'établissement",
        "fin_scolarite" => "terme de la scolarité",
        _ => "autre",
    };
    view! {
        <li class="dis-personne">
            <p>{format!("Effacée le {} · {motif}", date_heure_paris(f.efface_le))}</p>
            <Bouton variante=Variante::Discret on_click=Callback::new(move |_| {
                ecriture.lancer(async move {
                    session::client().discipline_attestation_effacement(sanction).await.map(|a| {
                        let _ = attestation.try_set(Some(a));
                        "Attestation préparée.".to_string()
                    })
                });
            })>"Attestation d'effacement"</Bouton>
            {move || attestation.get().map(|a| {
                let texte = a.texte.clone();
                view! {
                    <p class="dis-recit">{a.texte.clone()}</p>
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
                        telecharger("attestation-effacement.txt", "text/plain", &texte, ecriture);
                    })>"Télécharger l'attestation"</Bouton>
                }
            })}
        </li>
    }
}

/// Saisie d'une demande, pose d'un gel et terme de la scolarité pour l'élève choisi.
#[component]
fn GestesEleve(eleve: Uuid, nom: String, ecriture: Ecriture) -> impl IntoView {
    let qualite = RwSignal::new("titulaire".to_string());
    let recue = RwSignal::new(String::new());
    let nouvel = RwSignal::new(String::new());
    let saisir = move |_| {
        let t = recue.get_untracked();
        let demandee_le = date_saisie(&t);
        if !t.trim().is_empty() && demandee_le.is_none() {
            ecriture
                .erreur
                .set(Some("Date de réception illisible.".into()));
            return;
        }
        let corps = DemandeEffacementBody {
            eleve_id: Some(eleve),
            qualite: Some(qualite.get_untracked()),
            demandee_le,
            nouvel_etablissement: texte_facultatif(&nouvel.get_untracked()),
        };
        ecriture.lancer_unique(
            "Réponse non reçue : vérifiez les demandes ouvertes avant de recommencer.",
            async move {
                session::client()
                    .discipline_demander_effacement(&corps)
                    .await
                    .map(|_| "Demande enregistrée.".to_string())
            },
        );
    };

    let motif = RwSignal::new("recours".to_string());
    let reference = RwSignal::new(String::new());
    let motivation = RwSignal::new(String::new());
    let revue = RwSignal::new(String::new());
    let geler = move |_| {
        let m = motivation.get_untracked().trim().to_string();
        if m.is_empty() {
            ecriture.erreur.set(Some("Motivez le gel.".into()));
            return;
        }
        let corps = GelBody {
            eleve_id: eleve,
            motif: motif.get_untracked(),
            reference: texte_facultatif(&reference.get_untracked()),
            motivation: m,
            debut: None,
            revue_le: date_saisie(&revue.get_untracked()),
        };
        ecriture.lancer_unique(
            "Réponse non reçue : vérifiez les dossiers gelés avant de recommencer.",
            async move {
                session::client()
                    .discipline_geler(&corps)
                    .await
                    .map(|_| "Dossier gelé.".to_string())
            },
        );
    };

    let terme = RwSignal::new(String::new());
    let constater = RwSignal::new(false);
    view! {
        <h3>{nom.clone()}</h3>
        <ReserveDirection>
        <fieldset>
            <legend>"Saisir une demande d'effacement reçue par écrit"</legend>
            <Selection id="dem-qualite" libelle="Qui demande" valeur=qualite options=options(QUALITES)/>
            <ChampTexte id="dem-recue" libelle="Reçue le (aujourd'hui par défaut, 3 jours au plus en arrière)" valeur=recue genre="date"/>
            <ChampTexte id="dem-nouvel" libelle="Nouvel établissement (facultatif)" valeur=nouvel/>
            <Bouton variante=Variante::Secondaire on_click=Callback::new(saisir)>"Enregistrer la demande"</Bouton>
        </fieldset>
        <fieldset>
            <legend>"Geler le dossier"</legend>
            <Selection id="gel-motif" libelle="Motif" valeur=motif options=options(MOTIFS_GEL)/>
            <ChampTexte id="gel-ref" libelle="Référence (facultative)" valeur=reference/>
            <ZoneTexte id="gel-motivation" libelle="Motivation (20 caractères au moins)" valeur=motivation requis=true/>
            <ChampTexte id="gel-revue" libelle="Revue prévue le (dans 6 mois par défaut)" valeur=revue genre="date"/>
            <Bouton variante=Variante::Primaire on_click=Callback::new(geler)>"Geler le dossier"</Bouton>
        </fieldset>
        <fieldset>
            <legend>"Terme de la scolarité dans le second degré"</legend>
            <ChampTexte id="fin-terme" libelle="Scolarité terminée le" valeur=terme genre="date"/>
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
                if date_saisie(&terme.get_untracked()).is_none() {
                    ecriture.erreur.set(Some("Indiquez la date du terme de la scolarité.".into()));
                } else {
                    constater.set(true);
                }
            })>"Constater le terme de la scolarité"</Bouton>
        </fieldset>
        </ReserveDirection>
        <Confirmation
            ouvert=constater
            id="fin-conf"
            titre="Constater le terme de la scolarité"
            message=format!("Toutes les sanctions de {nom} seront effacées, exclusion définitive comprise (sauf gel). C'est irréversible.")
            libelle_confirmer="Constater et effacer"
            danger=true
            on_confirmer=Callback::new(move |_| {
                let Some(le) = date_saisie(&terme.get_untracked()) else { return };
                ecriture.lancer(async move {
                    session::client().discipline_fin_scolarite(eleve, le).await.map(|f| {
                        match f.sanctions_effacees {
                            Some(n) => format!("Terme constaté : {n} sanction(s) effacée(s)."),
                            None => "Terme constaté : l'effacement attend la levée d'un gel.".to_string(),
                        }
                    })
                });
            })
        />
    }
}

// ═══════════════════════════════════ Droit d'accès, journal, archive ═══════════════════════════════════

#[component]
pub fn PageDossierDroits() -> impl IntoView {
    let choisi = RwSignal::new(None::<(Uuid, String)>);
    view! {
        <Title text="Droit d'accès et archives"/>
        <EnTetePage
            surtitre="Discipline".to_string()
            titre="Droit d'accès et archives".to_string()
            sous_titre="Extraire le dossier d'un élève, voir qui l'a consulté, ouvrir l'archive. Chaque lecture est enregistrée.".to_string()
        />
        <RechercheEleve id="acc-eleve" libelle="Élève" on_choisir=Callback::new(move |e| choisi.set(Some(e)))/>
        {move || choisi.get().map(|(id, nom)| view! { <DroitsEleve eleve=id nom=nom/> })}
    }
}

#[component]
fn DroitsEleve(eleve: Uuid, nom: String) -> impl IntoView {
    let ecriture = Ecriture::nouveau(Callback::new(|_| {}));
    let extrait = RwSignal::new(None::<ExtraitDossierDto>);
    let journal = RwSignal::new(None::<(Vec<AccesDossierDto>, HashMap<Uuid, String>)>);
    let archive = RwSignal::new(None::<Vec<TexteArchiveDto>>);
    let motif = RwSignal::new("droit_acces".to_string());
    let ouvrir = RwSignal::new(false);
    view! {
        <h2 class="dis-titre-section">{nom.clone()}</h2>
        <RetourEcriture ecriture=ecriture/>
        <section aria-labelledby="acc-extrait">
            <h3 id="acc-extrait">"Extraction pour un droit d'accès"</h3>
            <p class="texte-attenue">"Les autres élèves et les témoins n'y figurent pas. Relisez l'extrait avant de le remettre."</p>
            <Bouton variante=Variante::Primaire on_click=Callback::new(move |_| {
                ecriture.lancer(async move {
                    session::client().discipline_extraire_dossier(eleve).await.map(|d| {
                        let _ = extrait.try_set(Some(d));
                        "Dossier extrait.".to_string()
                    })
                });
            })>"Extraire le dossier"</Bouton>
            {move || extrait.get().map(|d| view! { <Extrait d=d ecriture=ecriture/> })}
        </section>
        <section aria-labelledby="acc-journal">
            <h3 id="acc-journal">"Journal des accès"</h3>
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
                ecriture.lancer(async move {
                    let lignes = session::client().discipline_journal_acces(eleve).await?;
                    let noms: HashMap<Uuid, String> = session::client()
                        .absp_annuaire()
                        .await
                        .map(|a| a.into_iter().filter_map(|x| x.user_id.map(|u| (u, x.nom_affiche))).collect())
                        .unwrap_or_default();
                    let _ = journal.try_set(Some((lignes, noms)));
                    Ok::<String, ent_web_api::ApiError>("Journal affiché.".to_string())
                });
            })>"Afficher le journal"</Bouton>
            {move || journal.get().map(|(lignes, noms)| {
                if lignes.is_empty() {
                    view! { <EtatVide titre="Aucun accès" message="Rien n'est journalisé sur ce dossier."/> }.into_any()
                } else {
                    view! {
                        <ul class="dis-personnes">
                            {lignes.into_iter().map(|l| {
                                let qui = match l.acteur_user_id {
                                    None => "ScolIA (automatique)".to_string(),
                                    Some(u) => noms.get(&u).cloned().unwrap_or_else(|| "Personne non listée".to_string()),
                                };
                                view! {
                                    <li class="dis-personne">{format!(
                                        "{} · {qui} · {} ({}){}",
                                        date_heure_paris(l.cree_le),
                                        l.action.replace('_', " "),
                                        l.objet_type.replace('_', " "),
                                        l.motif_code.map(|m| format!(" · motif : {}", m.replace('_', " "))).unwrap_or_default(),
                                    )}</li>
                                }
                            }).collect_view()}
                        </ul>
                    }.into_any()
                }
            })}
        </section>
        <section aria-labelledby="acc-archive">
            <h3 id="acc-archive">"Archive des textes effacés"</h3>
            <Selection id="acc-motif" libelle="Motif de la consultation" valeur=motif options=options(MOTIFS_CONSULTATION)/>
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvrir.set(true))>"Ouvrir l'archive"</Bouton>
            <Confirmation
                ouvert=ouvrir
                id="acc-archive-conf"
                titre="Ouvrir l'archive"
                message=format!("La consultation de l'archive de {nom} et son motif sont enregistrés à votre nom.")
                libelle_confirmer="Ouvrir"
                on_confirmer=Callback::new(move |_| {
                    let m = motif.get_untracked();
                    ecriture.lancer(async move {
                        session::client().discipline_consulter_archive(eleve, &m).await.map(|l| {
                            let _ = archive.try_set(Some(l));
                            "Archive ouverte.".to_string()
                        })
                    });
                })
            />
            {move || archive.get().map(|l| {
                if l.is_empty() {
                    view! { <EtatVide titre="Archive vide" message="Aucun texte n'a été archivé pour cet élève."/> }.into_any()
                } else {
                    view! {
                        <ul class="dis-personnes">
                            {l.into_iter().map(|t| view! {
                                <li class="dis-personne">
                                    <strong>{format!("{} · {}", t.objet_type.replace('_', " "), t.colonne.replace('_', " "))}</strong>
                                    <p class="dis-recit">{t.texte.clone().unwrap_or_else(|| "Texte éliminé au sort final.".to_string())}</p>
                                    <p class="texte-attenue">{format!(
                                        "Archivé le {} · sort final le {}",
                                        date_heure_paris(t.archive_le),
                                        date_longue(t.sort_final_le),
                                    )}</p>
                                </li>
                            }).collect_view()}
                        </ul>
                    }.into_any()
                }
            })}
        </section>
    }
}

#[component]
fn Extrait(d: ExtraitDossierDto, ecriture: Ecriture) -> impl IntoView {
    let fichier = serde_json::to_string_pretty(&d).unwrap_or_default();
    let resume = [
        ("Observations", d.observations.len()),
        ("Incidents", d.incidents.len()),
        ("Punitions", d.punitions.len()),
        ("Sanctions", d.sanctions.len()),
        ("Contestations des faits", d.contestations.len()),
        ("Gels", d.gels.len()),
        ("Demandes d'effacement", d.demandes_effacement.len()),
    ];
    view! {
        <dl class="dis-definitions">
            {resume.into_iter().map(|(l, n)| view! { <dt>{l}</dt><dd>{n.to_string()}</dd> }).collect_view()}
        </dl>
        <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
            telecharger("extrait-dossier-disciplinaire.json", "application/json", &fichier, ecriture);
        })>"Télécharger l'extrait complet"</Bouton>
        <ul class="dis-personnes">
            {d.observations.into_iter().map(|o| view! {
                <li class="dis-personne">{format!("Observation du {} : {}", date_heure_paris(o.cree_le), o.texte)}</li>
            }).collect_view()}
            {d.incidents.into_iter().map(|i| view! {
                <li class="dis-personne">{format!(
                    "Incident {} du {} · rôle : {} · {}",
                    i.numero,
                    date_heure_paris(i.survenu_le),
                    libelle(&super::modele::ROLES, &i.role).to_lowercase(),
                    i.texte_famille.unwrap_or_else(|| "aucun texte communiqué".to_string()),
                )}</li>
            }).collect_view()}
            {d.punitions.into_iter().map(|p| view! {
                <li class="dis-personne">{format!(
                    "Punition {} du {} : {}",
                    p.numero,
                    date_heure_paris(p.donnee_le),
                    p.motif_famille,
                )}</li>
            }).collect_view()}
            {d.sanctions.into_iter().map(|s| view! {
                <li class="dis-personne">{format!(
                    "{} décidée le {} · {}{}",
                    libelle(CATEGORIES, &s.categorie),
                    date_longue(s.decision_le),
                    s.faits_reproches,
                    s.efface_le.map(|e| format!(" · effacée le {}", date_heure_paris(e))).unwrap_or_default(),
                )}</li>
            }).collect_view()}
        </ul>
    }
}

// ═══════════════════════════════════ Sanction hors ScolIA ═══════════════════════════════════

#[component]
pub fn PageSanctionExterne() -> impl IntoView {
    let choisi = RwSignal::new(None::<(Uuid, String)>);
    view! {
        <Title text="Sanction prononcée hors ScolIA"/>
        <EnTetePage
            surtitre="Discipline".to_string()
            titre="Sanction prononcée hors ScolIA".to_string()
            sous_titre="Reprendre une sanction déjà prononcée. Aucune pièce n'est émise, aucun courrier n'est envoyé.".to_string()
        />
        <RechercheEleve id="ext-eleve" libelle="Élève" on_choisir=Callback::new(move |e| choisi.set(Some(e)))/>
        {move || choisi.get().map(|(id, nom)| view! { <FormulaireExterne eleve=id nom=nom/> })}
    }
}

#[component]
fn FormulaireExterne(eleve: Uuid, nom: String) -> impl IntoView {
    let ecriture = Ecriture::nouveau(Callback::new(|_| {}));
    let categorie = RwSignal::new("avertissement".to_string());
    let autorite = RwSignal::new("chef".to_string());
    let decision = RwSignal::new(String::new());
    let service = RwSignal::new("demi_pension".to_string());
    let duree = RwSignal::new(String::new());
    let debut = RwSignal::new(String::new());
    let heures = RwSignal::new(String::new());
    let sursis = RwSignal::new("aucun".to_string());
    let sursis_jours = RwSignal::new(String::new());
    let confirmer = RwSignal::new(false);
    let faite = RwSignal::new(None::<SanctionEnregistreeDto>);

    let exclusion_temporaire = Memo::new(move |_| {
        matches!(
            categorie.get().as_str(),
            "exclusion_classe" | "exclusion_etablissement" | "exclusion_service"
        )
    });
    let de_service = Memo::new(move |_| {
        matches!(
            categorie.get().as_str(),
            "exclusion_service" | "exclusion_definitive_service"
        )
    });
    let responsabilisation = Memo::new(move |_| categorie.get() == "responsabilisation");
    let partiel = Memo::new(move |_| sursis.get() == "partiel");

    // Un champ masqué n'est jamais envoyé.
    let preparer = move || -> Result<SanctionExterneBody, &'static str> {
        let decision_le =
            date_saisie(&decision.get_untracked()).ok_or("Indiquez la date de la décision.")?;
        let nombre = |s: RwSignal<String>, visible: bool| -> Result<Option<i16>, &'static str> {
            let t = s.get_untracked();
            if !visible || t.trim().is_empty() {
                return Ok(None);
            }
            t.trim()
                .parse()
                .map(Some)
                .map_err(|_| "Saisissez un nombre entier.")
        };
        let temporaire = exclusion_temporaire.get_untracked();
        Ok(SanctionExterneBody {
            eleve_id: eleve,
            decision_le,
            categorie: categorie.get_untracked(),
            autorite: autorite.get_untracked(),
            service: de_service.get_untracked().then(|| service.get_untracked()),
            duree_jours: nombre(duree, temporaire)?,
            debut: temporaire
                .then(|| date_saisie(&debut.get_untracked()))
                .flatten(),
            heures: nombre(heures, responsabilisation.get_untracked())?,
            sursis: sursis.get_untracked(),
            sursis_jours: nombre(sursis_jours, partiel.get_untracked())?,
        })
    };
    view! {
        <h2 class="dis-titre-section">{nom.clone()}</h2>
        <RetourEcriture ecriture=ecriture/>
        <Selection id="ext-categorie" libelle="Sanction" valeur=categorie options=options(CATEGORIES)/>
        <Selection id="ext-autorite" libelle="Prononcée par" valeur=autorite options=options(&[
            ("chef", "Chef d'établissement"), ("conseil", "Conseil de discipline"),
            ("conseil_departemental", "Conseil de discipline départemental"), ("recteur", "Recteur (sur appel)"),
        ])/>
        <ChampTexte id="ext-decision" libelle="Date de la décision" valeur=decision genre="date" requis=true/>
        <Show when=move || de_service.get()>
            <Selection id="ext-service" libelle="Service annexe" valeur=service options=options(&[
                ("demi_pension", "Demi-pension"), ("internat", "Internat"), ("autre", "Autre service annexe"),
            ])/>
        </Show>
        <Show when=move || exclusion_temporaire.get()>
            <ChampTexte id="ext-duree" libelle="Durée en jours" valeur=duree genre="number"/>
            <ChampTexte id="ext-debut" libelle="Début de l'exclusion" valeur=debut genre="date"/>
        </Show>
        <Show when=move || responsabilisation.get()>
            <ChampTexte id="ext-heures" libelle="Heures de responsabilisation" valeur=heures genre="number"/>
        </Show>
        <Selection id="ext-sursis" libelle="Sursis" valeur=sursis options=options(&[
            ("aucun", "Sans sursis"), ("total", "Sursis total"), ("partiel", "Sursis partiel"),
        ])/>
        <Show when=move || partiel.get()>
            <ChampTexte id="ext-sursis-jours" libelle="Jours avec sursis" valeur=sursis_jours genre="number"/>
        </Show>
        <Bouton variante=Variante::Primaire on_click=Callback::new(move |_| match preparer() {
            Ok(_) => confirmer.set(true),
            Err(m) => ecriture.erreur.set(Some(m.to_string())),
        })>"Enregistrer la sanction"</Bouton>
        <Confirmation
            ouvert=confirmer
            id="ext-conf"
            titre="Enregistrer la sanction"
            message=format!("La sanction est inscrite au dossier de {nom}. Elle ne peut pas être supprimée depuis cet écran : vérifiez la catégorie et les dates.")
            libelle_confirmer="Inscrire au dossier"
            on_confirmer=Callback::new(move |_| {
                let Ok(corps) = preparer() else { return };
                ecriture.lancer_unique(
                    "Réponse non reçue : vérifiez le dossier de l'élève avant de recommencer.",
                    async move {
                        session::client().discipline_enregistrer_sanction_externe(&corps).await.map(|s| {
                            let message = format!("Sanction {} enregistrée.", s.numero);
                            let _ = faite.try_set(Some(s));
                            message
                        })
                    },
                );
            })
        />
        {move || faite.get().map(|s| view! {
            <Alerte niveau=Niveau::Succes titre=format!("Sanction {} enregistrée", s.numero)>
                <p>{match s.efface_prevu_le {
                    Some(d) => format!("Elle s'effacera le {}.", date_longue(d)),
                    None => "Elle s'effacera au terme de la scolarité.".to_string(),
                }}</p>
            </Alerte>
        })}
    }
}

// ═══════════════════════════════════ Contestations des faits (personnel) ═══════════════════════════════════

#[component]
pub fn PageContestationsFaits() -> impl IntoView {
    let params = use_params_map();
    let liste = LocalResource::new(move || {
        let id = params
            .read()
            .get("id")
            .and_then(|s| Uuid::parse_str(&s).ok());
        async move {
            match id {
                Some(id) => session::client().discipline_contestations_faits(id).await,
                None => Err(ent_web_api::ApiError::Introuvable(String::new())),
            }
        }
    });
    view! {
        <Title text="Contestations des faits"/>
        <EnTetePage
            surtitre="Discipline".to_string()
            titre="Contestations des faits".to_string()
            sous_titre="Ce que la famille ou l'élève majeur a joint à la procédure. Les faits ne sont pas modifiés.".to_string()
        />
        {move || match liste.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement des contestations…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/>
            }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! {
                <EtatVide titre="Aucune contestation" message="Rien n'a été joint à cette procédure."/>
            }.into_any(),
            Some(Ok(l)) => view! { <Contestations l=l/> }.into_any(),
        }}
    }
}

#[component]
fn Contestations(l: Vec<ContestationFaitsDto>) -> impl IntoView {
    view! {
        <ul class="dis-personnes">
            {l.into_iter().map(|c| view! {
                <li class="dis-personne">
                    <p class="texte-attenue">{format!("Déposée le {}", date_heure_paris(c.deposee_le))}</p>
                    <p class="dis-recit">{c.texte}</p>
                </li>
            }).collect_view()}
        </ul>
    }
}

// ═══════════════════════════════════ Famille et élève ═══════════════════════════════════

#[component]
pub fn PageEffacementFamille() -> impl IntoView {
    let droits = use_droits();
    let ctx = session::use_session();
    view! {
        <Title text="Effacement et contestation"/>
        <EnTetePage
            titre="Effacement et contestation".to_string()
            sous_titre="Demander l'effacement des sanctions au changement d'établissement, ou contester les faits d'une procédure.".to_string()
        />
        {move || match ctx.moi.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ctx.moi.refetch())/> }.into_any(),
            Some(Ok(moi)) => {
                let d = droits.get();
                if d.portail_famille {
                    view! { <FamilleEnfants/> }.into_any()
                } else if d.mes_absences {
                    match moi.eleve_id {
                        Some(id) => view! { <DossierFamille eleve=id parent=false nom="Mon dossier".to_string()/> }.into_any(),
                        None => view! {
                            <EtatVide titre="Compte non lié à une fiche élève" message="Contactez le secrétariat."/>
                        }.into_any(),
                    }
                } else {
                    view! { <AccesRefuse message="Cet écran est réservé aux familles et aux élèves."/> }.into_any()
                }
            }
        }}
    }
}

#[component]
fn FamilleEnfants() -> impl IntoView {
    let enfants = LocalResource::new(|| async { session::client().enfants_discipline().await });
    view! {
        {move || match enfants.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement de vos enfants…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| enfants.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! {
                <EtatVide titre="Aucun enfant rattaché" message="Aucun enfant n'est lié à votre compte. Contactez le secrétariat."/>
            }.into_any(),
            Some(Ok(l)) => view! {
                {l.into_iter().map(|e: Enfant| {
                    let nom = format!("{} {}", e.prenom.trim(), e.nom.trim());
                    view! { <DossierFamille eleve=e.id parent=true nom=nom/> }
                }).collect_view()}
            }.into_any(),
        }}
    }
}

#[component]
fn DossierFamille(eleve: Uuid, parent: bool, nom: String) -> impl IntoView {
    let version = RwSignal::new(0u32);
    let demandes = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().discipline_mes_demandes_effacement().await }
    });
    let procedures = LocalResource::new(move || async move {
        session::client().discipline_procedures_famille(eleve).await
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let nouvel = RwSignal::new(String::new());
    let confirmer = RwSignal::new(false);
    view! {
        <section class="dis-enfant" aria-label=nom.clone()>
            <h2 class="dis-titre-section">{nom.clone()}</h2>
            <RetourEcriture ecriture=ecriture/>
            <h3>"Demande d'effacement"</h3>
            {move || match demandes.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement de vos demandes…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| demandes.refetch())/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="dis-personnes">
                        {l.into_iter().filter(|d| d.eleve_id == eleve).map(|d| view! {
                            <li class="dis-personne">
                                <p>{format!("Demande du {}", date_longue(d.demandee_le))}</p>
                                <p>{etat_demande(&d)}</p>
                            </li>
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
            <p>"Au changement d'établissement, l'effacement des sanctions peut être demandé, sauf l'exclusion définitive. Sans réponse sous deux mois, la demande est acceptée."</p>
            <ChampTexte id=format!("fam-nouvel-{eleve}") libelle="Nouvel établissement (facultatif)" valeur=nouvel/>
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| confirmer.set(true))>"Demander l'effacement"</Bouton>
            <Confirmation
                ouvert=confirmer
                id=format!("fam-eff-{eleve}")
                titre="Demander l'effacement"
                message="Votre demande est transmise à la direction. Une fois acceptée, l'effacement ne s'annule pas."
                libelle_confirmer="Envoyer la demande"
                on_confirmer=Callback::new(move |_| {
                    let corps = DemandeEffacementBody {
                        eleve_id: parent.then_some(eleve),
                        qualite: None,
                        demandee_le: None,
                        nouvel_etablissement: texte_facultatif(&nouvel.get_untracked()),
                    };
                    ecriture.lancer_unique(
                        "Réponse non reçue : vérifiez vos demandes avant de recommencer.",
                        async move {
                            session::client().discipline_demander_effacement(&corps).await
                                .map(|_| "Votre demande est transmise.".to_string())
                        },
                    );
                })
            />
            <h3>"Contester des faits"</h3>
            {move || match procedures.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des procédures…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| procedures.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! {
                    <EtatVide titre="Aucune procédure" message="Aucune procédure disciplinaire ne vous concerne."/>
                }.into_any(),
                Some(Ok(l)) => view! {
                    {l.into_iter().map(|p| view! { <ContesterProcedure p=p/> }).collect_view()}
                }.into_any(),
            }}
        </section>
    }
}

#[component]
fn ContesterProcedure(p: ProcedureFamilleDto) -> impl IntoView {
    let id = p.id;
    let version = RwSignal::new(0u32);
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().discipline_contestations_faits(id).await }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let texte = RwSignal::new(String::new());
    let confirmer = RwSignal::new(false);
    view! {
        <article class="dis-personne" aria-label=format!("Procédure {}", p.numero)>
            <h4>{format!("Procédure {}", p.numero)}</h4>
            {p.faits_reproches.clone().map(|f| view! { <p>{format!("Ce qui est reproché : {f}")}</p> })}
            {move || match liste.get() {
                None => view! { <Squelette lignes=1 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) => view! { <Contestations l=l/> }.into_any(),
            }}
            <RetourEcriture ecriture=ecriture/>
            <ZoneTexte id=format!("cf-{id}") libelle="Votre contestation des faits (20 caractères au moins)" valeur=texte/>
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
                if texte.get_untracked().trim().is_empty() {
                    ecriture.erreur.set(Some("Expliquez ce que vous contestez.".into()));
                } else {
                    confirmer.set(true);
                }
            })>"Joindre au dossier"</Bouton>
            <Confirmation
                ouvert=confirmer
                id=format!("cf-conf-{id}")
                titre="Joindre la contestation"
                message="Votre texte est versé au dossier et ne pourra plus être modifié ni retiré."
                libelle_confirmer="Joindre"
                on_confirmer=Callback::new(move |_| {
                    let t = texte.get_untracked().trim().to_string();
                    ecriture.lancer_unique(
                        "Réponse non reçue : vérifiez la liste avant de recommencer.",
                        async move {
                            session::client().discipline_contester_faits(id, &t).await.map(|_| {
                                texte.set(String::new());
                                "Contestation jointe au dossier.".to_string()
                            })
                        },
                    );
                })
            />
        </article>
    }
}
