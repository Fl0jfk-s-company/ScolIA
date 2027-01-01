//! Préparer et produire la DSN : ce qui manque, les saisies (employeur, salariés, codes), la génération et les signalements.
//! Le serveur reste l'autorité : il contrôle, produit et conserve le fichier.

use chrono::{Datelike, NaiveDate};
use ent_types::paie_dsn::*;
use ent_web_ui::{Bouton, Case, ChampTexte, Selection, Squelette, Variante};
use leptos::prelude::*;
use uuid::Uuid;

use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::aujourdhui;

fn date(s: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(s.trim(), "%Y-%m-%d").ok()
}

fn texte(s: &str) -> RwSignal<String> {
    RwSignal::new(s.to_string())
}

#[component]
pub fn Preparation(version_liste: RwSignal<u32>) -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| {
        version.update(|v| *v += 1);
        version_liste.update(|v| *v += 1);
    }));
    // Par défaut le mois précédent : c'est celui qui se déclare.
    let jour = aujourdhui();
    let (a, m) = if jour.month() == 1 {
        (jour.year() - 1, 12)
    } else {
        (jour.year(), jour.month() - 1)
    };
    let employeur = RwSignal::new(String::new());
    let annee = texte(&a.to_string());
    let mois = texte(&m.to_string());
    let reel = RwSignal::new(false);
    let manques = RwSignal::new(Vec::<ManqueDsnDto>::new());
    let demande = RwSignal::new(None::<(Uuid, i32, i32)>);
    let employeurs = LocalResource::new(|| async { session::client().rh_employeurs().await });
    let preparation = LocalResource::new(move || {
        let _ = version.get();
        let d = demande.get();
        async move {
            match d {
                Some((e, a, m)) => Some(session::client().paie_dsn_preparer(e, a, m).await),
                None => None,
            }
        }
    });
    let choix = move || {
        Some((
            Uuid::parse_str(&employeur.get_untracked()).ok()?,
            annee.get_untracked().trim().parse::<i32>().ok()?,
            mois.get_untracked().trim().parse::<i32>().ok()?,
        ))
    };
    let verifier = Callback::new(move |_| match choix() {
        Some(c) => {
            manques.set(Vec::new());
            demande.set(Some(c));
        }
        None => ecriture
            .erreur
            .set(Some("Choisissez l'employeur, l'année et le mois.".into())),
    });
    let produire = Callback::new(move |_| {
        let Some((employeur_id, annee, mois)) = choix() else {
            ecriture.manque("Choisissez l'employeur et le mois.");
            return;
        };
        let reel = reel.get_untracked();
        ecriture.lancer(async move {
            let r = session::client()
                .paie_dsn_generer(&GenererDsnBody {
                    employeur_id,
                    annee,
                    mois,
                    reel,
                })
                .await?;
            manques.set(r.manques);
            Ok(if r.dsn.is_some() {
                "DSN produite : téléchargez-la et passez-la dans DSN-Val.".to_string()
            } else {
                "Rien n'a été produit : complétez les éléments listés.".to_string()
            })
        });
    });
    view! {
        <RetourEcriture ecriture=ecriture/>
        <section class="rhe-section" aria-labelledby="dsn-prep">
            <h2 id="dsn-prep" class="vs-section-titre">"Produire la DSN du mois"</h2>
            {move || match employeurs.get() {
                Some(Ok(l)) => {
                    if employeur.get_untracked().is_empty() {
                        if let Some(e) = l.first() {
                            employeur.set(e.id.to_string());
                        }
                    }
                    let options = l.into_iter().map(|e| (e.id.to_string(), e.raison_sociale)).collect::<Vec<_>>();
                    view! { <Selection id="dsn-employeur" libelle="Employeur" valeur=employeur options=options/> }.into_any()
                }
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| employeurs.refetch())/> }.into_any(),
                None => view! { <Squelette lignes=1 libelle="Chargement des employeurs…"/> }.into_any(),
            }}
            <ChampTexte id="dsn-annee" libelle="Année" valeur=annee genre="number"/>
            <ChampTexte id="dsn-mois" libelle="Mois (1 à 12)" valeur=mois genre="number"/>
            <Case id="dsn-reel" libelle="Envoi réel (sinon fichier de test, sans effet)" coche=reel/>
            <Bouton variante=Variante::Secondaire on_click=verifier>"Vérifier les données"</Bouton>
            <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=produire>"Produire la DSN"</Bouton>
            {move || view! { <Manques liste=manques.get()/> }}
            {move || match preparation.get() {
                Some(Some(Ok(p))) => view! { <Saisies p=p ecriture=ecriture/> }.into_any(),
                Some(Some(Err(e))) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| preparation.refetch())/> }.into_any(),
                _ => ().into_any(),
            }}
        </section>
        <Signalement ecriture=ecriture manques=manques/>
    }
}

#[component]
fn Manques(liste: Vec<ManqueDsnDto>) -> impl IntoView {
    (!liste.is_empty()).then(|| {
        view! {
            <div role="status">
                <p><strong>"Ce qui manque"</strong></p>
                <ul>
                    {liste.into_iter().map(|m| view! {
                        <li>{format!("{} : {} — à saisir dans {}", m.qui, m.quoi, m.ou)}</li>
                    }).collect_view()}
                </ul>
            </div>
        }
    })
}

#[component]
fn Saisies(p: PreparationDsnDto, ecriture: Ecriture) -> impl IntoView {
    let pret = p.manques.is_empty();
    view! {
        {pret.then(|| view! { <p role="status">"Toutes les données nécessaires sont présentes."</p> })}
        <Manques liste=p.manques/>
        <details>
            <summary>"Employeur et organismes"</summary>
            <Employeur p=p.parametres ecriture=ecriture/>
        </details>
        <details>
            <summary>"Données des salariés"</summary>
            {p.salaries.into_iter().map(|s| view! { <Salarie s=s ecriture=ecriture/> }).collect_view()}
        </details>
    }
}

#[component]
fn Employeur(p: ParametresDsnDto, ecriture: Ecriture) -> impl IntoView {
    let id = p.employeur_id;
    let champs: Vec<(&'static str, &'static str, RwSignal<String>)> = vec![
        (
            "emetteur_siret",
            "SIRET de l'émetteur (vide : celui de l'employeur)",
            texte(&p.emetteur_siret),
        ),
        (
            "emetteur_raison_sociale",
            "Raison sociale de l'émetteur (vide : celle de l'employeur)",
            texte(&p.emetteur_raison_sociale),
        ),
        ("voie", "Adresse : numéro et voie", texte(&p.voie)),
        ("code_postal", "Code postal", texte(&p.code_postal)),
        ("localite", "Commune", texte(&p.localite)),
        (
            "contact_civilite",
            "Civilité du contact (code à 2 chiffres du cahier technique)",
            texte(&p.contact_civilite),
        ),
        ("contact_nom", "Nom du contact", texte(&p.contact_nom)),
        (
            "contact_courriel",
            "Courriel du contact",
            texte(&p.contact_courriel),
        ),
        (
            "siege_nic",
            "NIC du siège (vide : celui de l'employeur)",
            texte(&p.siege_nic),
        ),
        ("code_apen", "Code APEN", texte(&p.code_apen)),
        (
            "champ_declaration",
            "Champ de la déclaration (vide : 01, à contrôler)",
            texte(&p.champ_declaration),
        ),
        (
            "pas_type_taux",
            "Type de taux du prélèvement à la source (vide : 01, à contrôler)",
            texte(&p.pas_type_taux),
        ),
        (
            "regime_maladie",
            "Régime maladie (vide : 200, à contrôler)",
            texte(&p.regime_maladie),
        ),
        (
            "regime_vieillesse",
            "Régime vieillesse (vide : 200, à contrôler)",
            texte(&p.regime_vieillesse),
        ),
        ("urssaf", "Identifiant URSSAF", texte(&p.urssaf)),
        (
            "retraite",
            "Identifiant de la caisse de retraite complémentaire",
            texte(&p.retraite),
        ),
        (
            "prevoyance",
            "Identifiant de l'organisme de prévoyance",
            texte(&p.prevoyance),
        ),
        (
            "mutuelle",
            "Identifiant de la complémentaire santé",
            texte(&p.mutuelle),
        ),
    ];
    // Un code complémentaire par ligne : rubrique code destinataire.
    let codes = texte(
        &p.codes
            .iter()
            .map(|c| format!("{} {} {}", c.rubrique, c.code, c.famille))
            .collect::<Vec<_>>()
            .join(" ; "),
    );
    let valeurs: Vec<(&'static str, RwSignal<String>)> =
        champs.iter().map(|c| (c.0, c.2)).collect();
    let enregistrer = Callback::new(move |_| {
        let mut objet = serde_json::Map::new();
        objet.insert("employeur_id".into(), serde_json::json!(id));
        for (nom, v) in &valeurs {
            objet.insert((*nom).into(), serde_json::json!(v.get_untracked()));
        }
        let lus: Vec<CodeDsnDto> = codes
            .get_untracked()
            .split(';')
            .filter_map(|l| {
                let mut x = l.split_whitespace();
                Some(CodeDsnDto {
                    rubrique: x.next()?.into(),
                    code: x.next().unwrap_or_default().into(),
                    famille: x.next().unwrap_or_default().into(),
                })
            })
            .collect();
        objet.insert("codes".into(), serde_json::json!(lus));
        ecriture.lancer(async move {
            let p: ParametresDsnDto =
                serde_json::from_value(serde_json::Value::Object(objet)).unwrap_or_default();
            session::client().paie_dsn_parametrer(&p).await?;
            Ok("Données de l'employeur enregistrées.".to_string())
        });
    });
    view! {
        {champs.into_iter().map(|(nom, libelle, v)| view! {
            <ChampTexte id=format!("dsn-emp-{nom}") libelle=libelle valeur=v/>
        }).collect_view()}
        <ChampTexte id="dsn-codes" libelle="Codes de cotisation complémentaires" valeur=codes
            aide="Seulement pour les cotisations signalées sans code : « rubrique code destinataire », séparées par « ; ». Destinataire : urssaf, retraite, prevoyance ou mutuelle."/>
        <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=enregistrer>"Enregistrer"</Bouton>
    }
}

#[component]
fn Salarie(s: SalarieDsnDto, ecriture: Ecriture) -> impl IntoView {
    let id = s.salarie_id;
    let nom = s.nom.clone();
    let naissance = texte(&s.date_naissance.map(|d| d.to_string()).unwrap_or_default());
    let sexe = texte(&s.sexe);
    let champs: Vec<(&'static str, &'static str, RwSignal<String>)> = vec![
        (
            "lieu_naissance",
            "Commune de naissance",
            texte(&s.lieu_naissance),
        ),
        ("voie", "Adresse : numéro et voie", texte(&s.voie)),
        ("code_postal", "Code postal", texte(&s.code_postal)),
        ("localite", "Commune", texte(&s.localite)),
        (
            "nature_contrat",
            "Nature du contrat (vide : 01 CDI, 02 CDD)",
            texte(&s.nature_contrat),
        ),
        (
            "statut_conventionnel",
            "Statut conventionnel (code à 2 chiffres)",
            texte(&s.statut_conventionnel),
        ),
        (
            "statut_retraite",
            "Statut catégoriel retraite complémentaire (code à 2 chiffres)",
            texte(&s.statut_retraite),
        ),
        ("pcs", "Code PCS-ESE", texte(&s.pcs)),
        (
            "libelle_emploi",
            "Libellé de l'emploi",
            texte(&s.libelle_emploi),
        ),
    ];
    let valeurs: Vec<(&'static str, RwSignal<String>)> =
        champs.iter().map(|c| (c.0, c.2)).collect();
    let enregistrer = Callback::new(move |_| {
        let mut objet = serde_json::Map::new();
        objet.insert("salarie_id".into(), serde_json::json!(id));
        objet.insert("sexe".into(), serde_json::json!(sexe.get_untracked()));
        objet.insert(
            "date_naissance".into(),
            serde_json::json!(date(&naissance.get_untracked())),
        );
        for (n, v) in &valeurs {
            objet.insert((*n).into(), serde_json::json!(v.get_untracked()));
        }
        ecriture.lancer(async move {
            let s: SalarieDsnDto =
                serde_json::from_value(serde_json::Value::Object(objet)).unwrap_or_default();
            session::client().paie_dsn_salarie_saisir(&s).await?;
            Ok("Données du salarié enregistrées.".to_string())
        });
    });
    view! {
        <details>
            <summary>{nom}</summary>
            <Selection id=format!("dsn-sexe-{id}") libelle="Sexe" valeur=sexe options={vec![
                (String::new(), "D'après le numéro de sécurité sociale".into()),
                ("01".into(), "Homme".into()),
                ("02".into(), "Femme".into()),
            ]}/>
            <ChampTexte id=format!("dsn-naissance-{id}") libelle="Date de naissance" valeur=naissance genre="date"/>
            {champs.into_iter().map(|(n, libelle, v)| view! {
                <ChampTexte id=format!("dsn-{n}-{id}") libelle=libelle valeur=v/>
            }).collect_view()}
            <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=enregistrer>"Enregistrer"</Bouton>
        </details>
    }
}

#[component]
fn Signalement(ecriture: Ecriture, manques: RwSignal<Vec<ManqueDsnDto>>) -> impl IntoView {
    let salarie = texte("");
    let nature = texte("arret");
    let dernier = texte("");
    let evenement = texte("");
    let connaissance = texte("");
    let motif = texte("");
    let subrogation = RwSignal::new(false);
    let reel = RwSignal::new(false);
    let salaries = LocalResource::new(|| async { session::client().rh_salaries().await });
    let produire = Callback::new(move |_| {
        let Ok(salarie_id) = Uuid::parse_str(&salarie.get_untracked()) else {
            ecriture.erreur.set(Some("Choisissez le salarié.".into()));
            return;
        };
        let b = SignalementDsnBody {
            salarie_id,
            nature: nature.get_untracked(),
            reel: reel.get_untracked(),
            connaissance: date(&connaissance.get_untracked()),
            dernier_jour_travaille: date(&dernier.get_untracked()),
            date_evenement: date(&evenement.get_untracked()),
            motif: motif.get_untracked(),
            motif_reprise: String::new(),
            subrogation: subrogation.get_untracked(),
            dernier_jour_paye: None,
        };
        ecriture.lancer(async move {
            let r = session::client().paie_dsn_signaler(&b).await?;
            manques.set(r.manques);
            Ok(if r.dsn.is_some() {
                "Signalement produit : téléchargez-le dans la liste.".to_string()
            } else {
                "Rien n'a été produit : complétez les éléments listés plus haut.".to_string()
            })
        });
    });
    view! {
        <section class="rhe-section" aria-labelledby="dsn-sig">
            <h2 id="dsn-sig" class="vs-section-titre">"Signaler un arrêt ou une fin de contrat"</h2>
            {move || match salaries.get() {
                Some(Ok(l)) => {
                    let mut options = vec![(String::new(), "Choisir…".to_string())];
                    options.extend(l.into_iter().map(|s| (s.id.to_string(), s.nom.unwrap_or(s.matricule))));
                    view! { <Selection id="dsn-sig-salarie" libelle="Salarié" valeur=salarie options=options/> }.into_any()
                }
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| salaries.refetch())/> }.into_any(),
                None => view! { <Squelette lignes=1 libelle="Chargement des salariés…"/> }.into_any(),
            }}
            <Selection id="dsn-sig-nature" libelle="Événement" valeur=nature options={vec![
                ("arret".into(), "Arrêt de travail".into()),
                ("reprise".into(), "Reprise anticipée".into()),
                ("fin_contrat".into(), "Fin de contrat".into()),
            ]}/>
            <p>"Les champs laissés vides sont repris de l'arrêt enregistré ou du contrat."</p>
            <ChampTexte id="dsn-sig-dernier" libelle="Dernier jour travaillé" valeur=dernier genre="date"/>
            <ChampTexte id="dsn-sig-date" libelle="Fin prévue de l'arrêt, date de reprise ou de fin du contrat" valeur=evenement genre="date"/>
            <ChampTexte id="dsn-sig-connu" libelle="Date à laquelle vous l'avez appris" valeur=connaissance genre="date"/>
            <ChampTexte id="dsn-sig-motif" libelle="Code du motif (arrêt : 2 chiffres, 01 maladie ; rupture : 3 chiffres)" valeur=motif/>
            <Case id="dsn-sig-subro" libelle="Subrogation des indemnités journalières" coche=subrogation/>
            <Case id="dsn-sig-reel" libelle="Envoi réel (sinon test)" coche=reel/>
            <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=produire>"Produire le signalement"</Bouton>
        </section>
    }
}
