//! Enseignements transversaux : `/web/transversaux`. Le programme par niveau, qui intervient dans quelle classe, ce
//! qui reste à couvrir, et la validation par le responsable du domaine. Le serveur juge chaque droit.

use ent_types::transversaux::*;
use ent_web_ui::{
    Badge, Bouton, ChampTexte, EnTetePage, EtatVide, Selection, Squelette, TonEtat, Variante,
    ZoneTexte,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

#[component]
pub fn PageTransversaux() -> impl IntoView {
    let ecran = LocalResource::new(|| async { session::client().transversaux().await });
    let recharger = Callback::new(move |_| ecran.refetch());
    // Le filtre survit aux rechargements.
    let niveau = RwSignal::new(String::new());
    let mut options = vec![(String::new(), "Tous les niveaux".to_string())];
    options.extend(
        NIVEAUX
            .iter()
            .map(|n| (n.to_string(), libelle_niveau(n).to_string())),
    );
    view! {
        <Title text="Enseignements transversaux"/>
        <EnTetePage
            surtitre="Vie de l'établissement".to_string()
            titre="Enseignements transversaux".to_string()
            sous_titre="Les séances prévues par niveau, qui les assure et ce qui reste à couvrir.".to_string()
        />
        <Selection id="trv-niveau" libelle="Niveau" valeur=niveau options=options/>
        {move || match ecran.get() {
            None => view! { <Squelette lignes=6 libelle="Chargement du programme…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=recharger/> }.into_any(),
            Some(Ok(e)) => view! { <Corps ecran=e niveau=niveau recharger=recharger/> }.into_any(),
        }}
    }
}

#[component]
fn Corps(
    ecran: EcranTransversauxDto,
    niveau: RwSignal<String>,
    recharger: Callback<()>,
) -> impl IntoView {
    let ecriture = Ecriture::nouveau(Callback::new(move |_| recharger.run(())));
    let classes = StoredValue::new(ecran.classes.clone());
    let personnels = StoredValue::new(ecran.personnels.clone());
    let vide = ecran.domaines.is_empty();
    let administre = ecran.administre;
    let installer = Callback::new(move |_| {
        ecriture.lancer(async move {
            session::client().trv_installer().await?;
            Ok("Programme installé. Nommez maintenant les responsables.".to_string())
        });
    });
    view! {
        <RetourEcriture ecriture=ecriture/>
        {(vide && !administre).then(|| view! { <EtatVide titre="Aucun programme" message="La direction n'a pas encore installé de programme."/> })}
        {ecran.domaines.into_iter().map(|d| view! {
            <Domaine d=d niveau=niveau classes=classes personnels=personnels administre=administre ecriture=ecriture/>
        }).collect_view()}
        {administre.then(|| view! {
            <section class="ra-section" aria-labelledby="trv-admin">
                <h2 id="trv-admin" class="vs-section-titre">"Programmes"</h2>
                <p class="eva-actions">
                    <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=installer>
                        "Installer le programme de vie affective (collège et lycée)"
                    </Bouton>
                </p>
                <NouveauDomaine ecriture=ecriture/>
            </section>
        })}
    }
}

#[component]
fn NouveauDomaine(ecriture: Ecriture) -> impl IntoView {
    let nom = RwSignal::new(String::new());
    let creer = Callback::new(move |_| {
        let body = DomaineTrvBody {
            libelle: nom.get_untracked(),
            ..Default::default()
        };
        ecriture.lancer(async move {
            session::client().trv_domaine(None, &body).await?;
            Ok("Domaine créé.".to_string())
        });
    });
    view! {
        <div class="eva-formulaire">
            <ChampTexte id="trv-nouveau" libelle="Autre domaine transversal" valeur=nom aide="Exemple : éducation aux médias."/>
        </div>
        <p class="eva-actions">
            <Bouton variante=Variante::Discret en_cours=ecriture.en_cours on_click=creer>"Ajouter ce domaine"</Bouton>
        </p>
    }
}

#[component]
fn Domaine(
    d: DomaineTrvDto,
    niveau: RwSignal<String>,
    classes: StoredValue<Vec<ClasseTrvDto>>,
    personnels: StoredValue<Vec<PersonneTrvDto>>,
    administre: bool,
    ecriture: Ecriture,
) -> impl IntoView {
    let je_pilote = d.je_pilote;
    let id = d.id;
    let titre_id = format!("trv-d-{}", id.simple());
    let responsables = StoredValue::new(d.responsables.clone());
    let libelle = StoredValue::new(d.libelle.clone());
    let description = StoredValue::new(d.description.clone());
    let noms = if d.responsables.is_empty() {
        "Aucun responsable nommé".to_string()
    } else {
        format!(
            "Responsable : {}",
            d.responsables
                .iter()
                .map(|p| p.nom.clone())
                .collect::<Vec<_>>()
                .join(", ")
        )
    };
    let seances = StoredValue::new(d.seances);
    let enregistrer_responsables = move |liste: Vec<Uuid>| {
        let body = DomaineTrvBody {
            libelle: libelle.get_value(),
            description: description.get_value(),
            responsables: liste,
        };
        ecriture.lancer(async move {
            session::client().trv_domaine(Some(id), &body).await?;
            Ok("Responsables enregistrés.".to_string())
        });
    };
    let nouveau = RwSignal::new(String::new());
    let ajouter = Callback::new(move |_| {
        if let Ok(u) = nouveau.get_untracked().parse::<Uuid>() {
            let mut l: Vec<Uuid> =
                responsables.with_value(|r| r.iter().map(|p| p.user_id).collect());
            l.push(u);
            enregistrer_responsables(l);
        }
    });
    let mut choix = vec![(String::new(), "Choisir une personne".to_string())];
    choix.extend(personnels.with_value(|p| {
        p.iter()
            .map(|p| (p.user_id.to_string(), p.nom.clone()))
            .collect::<Vec<_>>()
    }));
    view! {
        <section class="ra-section" aria-labelledby=titre_id.clone()>
            <h2 id=titre_id.clone() class="vs-section-titre">{d.libelle.clone()}</h2>
            <p class="texte-attenue">{noms}</p>
            {administre.then(|| view! {
                <div class="eva-formulaire">
                    <Selection id=format!("trv-r-{}", id.simple()) libelle="Nommer un responsable" valeur=nouveau options=choix/>
                </div>
                <p class="eva-actions">
                    <Bouton variante=Variante::Discret en_cours=ecriture.en_cours on_click=ajouter>"Nommer"</Bouton>
                    {responsables.get_value().into_iter().map(|p| {
                        let u = p.user_id;
                        view! {
                            <Bouton variante=Variante::Discret en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                let l = responsables.with_value(|r| r.iter().map(|p| p.user_id).filter(|x| *x != u).collect());
                                enregistrer_responsables(l);
                            })>{format!("Retirer {}", p.nom)}</Bouton>
                        }
                    }).collect_view()}
                </p>
            })}
            {move || {
                let filtre = niveau.get();
                NIVEAUX.iter().filter(|n| filtre.is_empty() || filtre == **n).flat_map(|n| {
                    seances.with_value(|v| v.iter().filter(|s| s.niveau == *n).cloned().collect::<Vec<_>>())
                }).map(|s| view! {
                    <Seance s=s classes=classes personnels=personnels je_pilote=je_pilote ecriture=ecriture/>
                }).collect_view()
            }}
            {je_pilote.then(|| view! { <NouvelleSeance domaine_id=id ecriture=ecriture/> })}
        </section>
    }
}

#[component]
fn NouvelleSeance(domaine_id: Uuid, ecriture: Ecriture) -> impl IntoView {
    let niveau = RwSignal::new("6e".to_string());
    let numero = RwSignal::new("1".to_string());
    let theme = RwSignal::new(String::new());
    let intervenant = RwSignal::new(String::new());
    let qui = RwSignal::new("libre".to_string());
    let discipline = RwSignal::new(String::new());
    let prefixe = domaine_id.simple().to_string();
    let niveaux = NIVEAUX
        .iter()
        .map(|n| (n.to_string(), libelle_niveau(n).to_string()))
        .collect::<Vec<_>>();
    let regles = vec![
        ("libre".to_string(), "Tout personnel".to_string()),
        (
            "discipline".to_string(),
            "Les professeurs d'une discipline".to_string(),
        ),
        ("sante".to_string(), "Psychologue ou infirmière".to_string()),
        (
            "association".to_string(),
            "Intervenant extérieur (le responsable inscrit)".to_string(),
        ),
    ];
    let creer = Callback::new(move |_| {
        let body = SeanceTrvBody {
            domaine_id,
            niveau: niveau.get_untracked(),
            numero: numero.get_untracked().trim().parse().unwrap_or(0),
            theme: theme.get_untracked(),
            intervenant: intervenant.get_untracked(),
            qui: qui.get_untracked(),
            discipline: Some(discipline.get_untracked()),
            mixte: true,
        };
        ecriture.lancer(async move {
            session::client().trv_seance(None, &body).await?;
            Ok("Séance ajoutée.".to_string())
        });
    });
    view! {
        <details>
            <summary>"Ajouter une séance"</summary>
            <div class="eva-formulaire">
                <Selection id=format!("trv-sn-{prefixe}") libelle="Niveau" valeur=niveau options=niveaux/>
                <ChampTexte id=format!("trv-so-{prefixe}") libelle="Numéro" valeur=numero genre="number"/>
                <ChampTexte id=format!("trv-st-{prefixe}") libelle="Thème" valeur=theme/>
                <ChampTexte id=format!("trv-si-{prefixe}") libelle="Intervenant attendu" valeur=intervenant/>
                <Selection id=format!("trv-sq-{prefixe}") libelle="Qui peut s'inscrire" valeur=qui options=regles/>
                <ChampTexte id=format!("trv-sd-{prefixe}") libelle="Discipline (si réservée)" valeur=discipline/>
            </div>
            <p class="eva-actions">
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=creer>"Ajouter"</Bouton>
            </p>
        </details>
    }
}

#[component]
fn Seance(
    s: SeanceTrvDto,
    classes: StoredValue<Vec<ClasseTrvDto>>,
    personnels: StoredValue<Vec<PersonneTrvDto>>,
    je_pilote: bool,
    ecriture: Ecriture,
) -> impl IntoView {
    let id = s.id;
    let du_niveau: Vec<ClasseTrvDto> = classes.with_value(|c| {
        c.iter()
            .filter(|c| c.niveau.as_deref() == Some(s.niveau.as_str()))
            .cloned()
            .collect()
    });
    let restantes: Vec<String> = du_niveau
        .iter()
        .filter(|c| {
            !s.positionnements
                .iter()
                .any(|p| p.classe_id == c.classe_id && p.etat == "valide")
        })
        .map(|c| c.code.clone())
        .collect();
    let couverture = if du_niveau.is_empty() {
        None
    } else if restantes.is_empty() {
        Some("Toutes les classes ont un intervenant validé.".to_string())
    } else {
        Some(format!(
            "Sans intervenant validé : {}.",
            restantes.join(", ")
        ))
    };
    let titre = format!(
        "{}, séance {} : {}",
        libelle_niveau(&s.niveau),
        s.numero,
        s.theme
    );
    let attendu = [
        Some(s.intervenant.clone()).filter(|x| !x.is_empty()),
        Some(
            if s.mixte {
                "Groupe mixte"
            } else {
                "Groupes non mixtes"
            }
            .to_string(),
        ),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>()
    .join(" · ");
    let retirer = Callback::new(move |_| {
        ecriture.lancer(async move {
            session::client().trv_retirer_seance(id).await?;
            Ok("Séance retirée du programme.".to_string())
        });
    });
    let peut = je_pilote || s.ouverte_a_moi;
    view! {
        <article class="per-carte">
            <div class="per-carte__tete"><strong>{titre}</strong></div>
            <p class="texte-attenue">{attendu}</p>
            {couverture.map(|c| view! { <p>{c}</p> })}
            <ul class="jvs-liste">
                {s.positionnements.into_iter().map(|p| view! { <Positionnement p=p je_pilote=je_pilote ecriture=ecriture/> }).collect_view()}
            </ul>
            {peut.then(|| view! { <Positionner seance_id=id classes=du_niveau personnels=personnels je_pilote=je_pilote ecriture=ecriture/> })}
            {je_pilote.then(|| view! {
                <p class="eva-actions">
                    <Bouton variante=Variante::Discret en_cours=ecriture.en_cours on_click=retirer>"Retirer cette séance"</Bouton>
                </p>
            })}
        </article>
    }
}

#[component]
fn Positionner(
    seance_id: Uuid,
    classes: Vec<ClasseTrvDto>,
    personnels: StoredValue<Vec<PersonneTrvDto>>,
    je_pilote: bool,
    ecriture: Ecriture,
) -> impl IntoView {
    let classe = RwSignal::new(String::new());
    let qui = RwSignal::new(String::new());
    let idee = RwSignal::new(String::new());
    let date = RwSignal::new(String::new());
    let p = seance_id.simple().to_string();
    let mut choix_classes = vec![(String::new(), "Choisir une classe".to_string())];
    choix_classes.extend(
        classes
            .iter()
            .map(|c| (c.classe_id.to_string(), c.code.clone())),
    );
    let mut choix_qui = vec![(String::new(), "Moi".to_string())];
    choix_qui.extend(personnels.with_value(|l| {
        l.iter()
            .map(|p| (p.user_id.to_string(), p.nom.clone()))
            .collect::<Vec<_>>()
    }));
    let envoyer = Callback::new(move |_| {
        let Ok(classe_id) = classe.get_untracked().parse() else {
            ecriture.lancer(async move {
                Err(ent_web_api::ApiError::Invalide(
                    "Choisissez une classe.".into(),
                ))
            });
            return;
        };
        let body = PositionnerBody {
            seance_id,
            classe_id,
            intervenant_id: qui.get_untracked().parse().ok(),
            idee: idee.get_untracked(),
            date_seance: date.get_untracked().parse().ok(),
        };
        ecriture.lancer(async move {
            session::client().trv_positionner(&body).await?;
            Ok("Positionnement enregistré.".to_string())
        });
    });
    view! {
        <details>
            <summary>{if je_pilote { "Inscrire un intervenant" } else { "Me positionner" }}</summary>
            <div class="eva-formulaire">
                <Selection id=format!("trv-pc-{p}") libelle="Classe" valeur=classe options=choix_classes/>
                {je_pilote.then(|| view! { <Selection id=format!("trv-pq-{p}") libelle="Intervenant" valeur=qui options=choix_qui aide="Un collègue que vous inscrivez est validé d'office."/> })}
                <ChampTexte id=format!("trv-pd-{p}") libelle="Date prévue" valeur=date genre="date"/>
                <ZoneTexte id=format!("trv-pi-{p}") libelle="Idée de séance" valeur=idee/>
            </div>
            <p class="eva-actions">
                <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=envoyer>"Enregistrer"</Bouton>
            </p>
        </details>
    }
}

#[component]
fn Positionnement(p: PositionnementDto, je_pilote: bool, ecriture: Ecriture) -> impl IntoView {
    let id = p.id;
    let cle = id.simple().to_string();
    let idee = RwSignal::new(p.idee.clone());
    let date = RwSignal::new(p.date_seance.map(|d| d.to_string()).unwrap_or_default());
    let commentaire = RwSignal::new(String::new());
    let ton = match p.etat.as_str() {
        "valide" => TonEtat::Ok,
        "a_modifier" => TonEtat::Avertissement,
        "refuse" => TonEtat::Mal,
        _ => TonEtat::Info,
    };
    let quand = p
        .date_seance
        .map(|d| format!(" · le {}", d.format("%d/%m/%Y")))
        .unwrap_or_default();
    let tete = format!("{} : {}{quand}", p.classe, p.nom);
    let modifiable = p.mien || je_pilote;
    let decidable = je_pilote && p.etat != "refuse";
    let enregistrer = Callback::new(move |_| {
        let body = ModifierPositionnementBody {
            idee: idee.get_untracked(),
            date_seance: date.get_untracked().parse().ok(),
        };
        ecriture.lancer(async move {
            session::client().trv_modifier(id, &body).await?;
            Ok("Positionnement mis à jour.".to_string())
        });
    });
    let decider = move |action: &'static str| {
        Callback::new(move |_| {
            let body = DecisionTrvBody {
                action: action.to_string(),
                commentaire: commentaire.get_untracked(),
            };
            ecriture.lancer(async move {
                session::client().trv_decider(id, &body).await?;
                Ok("Décision enregistrée.".to_string())
            });
        })
    };
    let retirer = Callback::new(move |_| {
        ecriture.lancer(async move {
            session::client().trv_retirer(id).await?;
            Ok("Positionnement retiré.".to_string())
        });
    });
    view! {
        <li class="jvs-ligne">
            <span>{tete.clone()}</span>
            <Badge libelle=libelle_etat(&p.etat).to_string() ton=ton/>
            {(!p.idee.is_empty()).then(|| view! { <p>{p.idee.clone()}</p> })}
            {(!p.commentaire.is_empty()).then(|| view! { <p class="per-refus">{p.commentaire.clone()}</p> })}
            {modifiable.then(|| view! {
                <details>
                    <summary aria-label=format!("Modifier ou décider : {tete}")>"Modifier"</summary>
                    <div class="eva-formulaire">
                        <ChampTexte id=format!("trv-md-{cle}") libelle="Date prévue" valeur=date genre="date"/>
                        <ZoneTexte id=format!("trv-mi-{cle}") libelle="Idée de séance" valeur=idee desactive=!p.mien || p.etat == "valide"/>
                    </div>
                    <p class="eva-actions">
                        <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=enregistrer>"Enregistrer"</Bouton>
                        <Bouton variante=Variante::Discret en_cours=ecriture.en_cours on_click=retirer>"Retirer"</Bouton>
                    </p>
                    {decidable.then(|| view! {
                        <div class="eva-formulaire">
                            <ChampTexte id=format!("trv-mc-{cle}") libelle="Commentaire (obligatoire pour demander des changements ou refuser)" valeur=commentaire/>
                        </div>
                        <p class="eva-actions">
                            <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=decider("valider")>"Valider"</Bouton>
                            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=decider("a_modifier")>"Demander des changements"</Bouton>
                            <Bouton variante=Variante::Discret en_cours=ecriture.en_cours on_click=decider("refuser")>"Refuser"</Bouton>
                        </p>
                    })}
                </details>
            })}
        </li>
    }
}
