//! **PAI** (socle 34, lot S3) : `/web/sante/pai`. Registre des projets d'accueil individualisés, versions figées,
//! signatures (compte ou document signé consigné), ordonnances, oppositions, reconduction provisoire et retrait.
//! Le chef d'établissement signe en série. Qui lit quoi est jugé par le serveur ; l'écran traduit ses refus.

pub mod modele;

use ent_web_api::{
    ApiError, ConsigneSaisie, EntreeConsigne, OppositionSaisie, PaiDetail, SerieChef,
    SignatureSaisie, VersionPai, VersionSaisie,
};
use ent_web_ui::{
    AccesRefuse, Badge, Bouton, Case, ChampTexte, Confirmation, EnTetePage, EtatVide, Selection,
    Squelette, TonEtat, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::composants_metier::recherche_eleve::RechercheEleve;
use crate::noyau::coquille::use_droits;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::{aujourdhui, date_longue};
use modele::*;

#[component]
pub fn PagePai() -> impl IntoView {
    let droits = use_droits();
    let ctx = session::use_session();
    view! {
        <Title text="PAI"/>
        <EnTetePage
            surtitre="Santé".to_string()
            titre="Projets d'accueil individualisés".to_string()
            sous_titre="Versions signées, ordonnances et oppositions. Chaque lecture est tracée.".to_string()
        />
        {move || match ctx.moi.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ctx.moi.refetch())/> }.into_any(),
            Some(Ok(_)) if !droits.get().personnel => view! { <AccesRefuse message="Cette page est réservée au personnel."/> }.into_any(),
            Some(Ok(_)) => view! { <Contenu/> }.into_any(),
        }}
    }
}

#[component]
fn Contenu() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let eleve = RwSignal::new(None::<(Uuid, String)>);
    view! {
        <RetourEcriture ecriture=ecriture/>
        <AChef ecriture=ecriture version=version/>
        <Registre eleve=eleve version=version/>
        <RentreeEtReleve/>
        <section aria-labelledby="pai-eleve">
            <h3 id="pai-eleve" class="vs-section-titre">"Le PAI d'un élève"</h3>
            <RechercheEleve id="pai-recherche" libelle="Élève" on_choisir=Callback::new(move |(i, n)| eleve.set(Some((i, n))))/>
            {move || eleve.get().map(|(i, nom)| view! { <Dossier eleve=i nom=nom ecriture=ecriture version=version/> })}
        </section>
    }
}

// ── Signature du chef d'établissement ─────────────────────────────────────────────────────────

#[component]
fn AChef(ecriture: Ecriture, version: RwSignal<u32>) -> impl IntoView {
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().pai_a_signer_chef().await }
    });
    view! {
        // Réservé à la direction : pour les autres, le serveur refuse et la section n'existe pas.
        {move || match liste.get() {
            Some(Ok(l)) if !l.is_empty() => {
                let serie: Vec<SerieChef> = l.iter().map(|x| SerieChef { pai_id: x.pai_id, version: x.version, empreinte: x.empreinte.clone() }).collect();
                let confirmer = RwSignal::new(false);
                let n = serie.len();
                view! {
                    <section aria-labelledby="pai-chef">
                        <h3 id="pai-chef" class="vs-section-titre">"À signer par le chef d'établissement"</h3>
                        <ul class="voy-liste voy-liste--simple">
                            {l.into_iter().map(|x| view! {
                                <li class="voy-ligne"><span>{format!("{} {} · {} · version {}", x.prenom, x.nom, x.classe.unwrap_or_default(), x.version)}</span></li>
                            }).collect_view()}
                        </ul>
                        <Bouton variante=Variante::Primaire on_click=Callback::new(move |_| confirmer.set(true))>{format!("Signer les {n} PAI")}</Bouton>
                        <Confirmation ouvert=confirmer id="pai-chef-confirmer" titre="Signer ces PAI ?" message="Votre signature porte sur la version affichée de chacun." libelle_confirmer="Signer"
                            on_confirmer=Callback::new(move |_| {
                                let serie = serie.clone();
                                ecriture.lancer(async move {
                                    let r = session::client().pai_signer_chef(&serie).await?;
                                    let refus: Vec<String> = r.iter().filter(|x| !x.ok).filter_map(|x| x.erreur.clone()).collect();
                                    Ok(if refus.is_empty() {
                                        format!("{} PAI signé(s).", r.len())
                                    } else {
                                        format!("{} signé(s), {} refusé(s) : {}", r.len() - refus.len(), refus.len(), refus.join(" ; "))
                                    })
                                });
                            })/>
                    </section>
                }.into_any()
            }
            _ => ().into_any(),
        }}
    }
}

// ── Registre ──────────────────────────────────────────────────────────────────────────────────

#[component]
fn Registre(eleve: RwSignal<Option<(Uuid, String)>>, version: RwSignal<u32>) -> impl IntoView {
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().pai_registre().await }
    });
    view! {
        <section aria-labelledby="pai-registre">
            <h3 id="pai-registre" class="vs-section-titre">"Registre"</h3>
            {move || match liste.get() {
                None => view! { <Squelette lignes=4 libelle="Chargement du registre…"/> }.into_any(),
                Some(Err(ApiError::Interdit(_))) => view! { <p class="texte-attenue">"Le registre est tenu par l'infirmerie. Les PAI à signer apparaissent sur cette page."</p> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun PAI" message="Cherchez un élève pour ouvrir son PAI."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="voy-liste voy-liste--simple">
                        {l.into_iter().map(|p| {
                            let nom = format!("{} {}", p.prenom, p.nom);
                            let choisi = (p.eleve_id, nom.clone());
                            let echeance = p.echeance.map(|d| format!(" · à renouveler le {}", date_longue(d))).unwrap_or_default();
                            view! {
                                <li class="voy-ligne">
                                    <span>{format!("{nom} · {} · {}{echeance}", p.classe.clone().unwrap_or_default(), libelle_etat(&p.etat))}</span>
                                    {alertes(&p).into_iter().map(|a| view! { <Badge libelle=a ton=TonEtat::Mal/> }).collect_view()}
                                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| eleve.set(Some(choisi.clone())))>"Ouvrir"</Bouton>
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
    }
}

// ── Tableau de rentrée et relevé ──────────────────────────────────────────────────────────────

fn a_faire(l: &ent_web_api::LigneRentree) -> Vec<&'static str> {
    [
        (l.a_rediger, "à rédiger"),
        (l.a_signer, "à signer"),
        (l.majeur_a_signer, "élève majeur à faire signer"),
        (l.ordonnance_attendue, "ordonnance attendue"),
        (l.a_renouveler, "à renouveler"),
        (l.reconduction_a_revoir, "reconduction à revoir"),
        (!l.trousse_presente, "pas de trousse"),
    ]
    .into_iter()
    .filter_map(|(oui, t)| oui.then_some(t))
    .collect()
}

/// Deux vues utiles à la rentrée, chargées à la demande (chaque lecture est tracée par le serveur).
#[component]
fn RentreeEtReleve() -> impl IntoView {
    let vue = RwSignal::new(None::<&'static str>);
    let rentree = LocalResource::new(move || {
        let v = vue.get();
        async move {
            match v {
                Some("rentree") => Some(session::client().pai_rentree().await),
                _ => None,
            }
        }
    });
    let releve = LocalResource::new(move || {
        let v = vue.get();
        async move {
            match v {
                Some("releve") => Some(session::client().pai_releve().await),
                _ => None,
            }
        }
    });
    view! {
        <section class="pile" aria-labelledby="pai-rentree">
            <h3 id="pai-rentree" class="vs-section-titre">"Rentrée et relevé"</h3>
            <div class="rangee">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| vue.set(Some("rentree")))>"Tableau de rentrée"</Bouton>
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| vue.set(Some("releve")))>"Relevé par élève"</Bouton>
            </div>
            {move || match rentree.get().flatten().filter(|_| vue.get() == Some("rentree")) {
                None => ().into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| rentree.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Rien à préparer" message="Aucun PAI en cours."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="voy-liste voy-liste--simple">
                        {l.into_iter().map(|x| {
                            let reste = a_faire(&x);
                            let texte = if reste.is_empty() { "prêt".to_string() } else { reste.join(", ") };
                            view! {
                                <li class="voy-ligne"><span>{format!("{} {} · {} : {texte}", x.prenom, x.nom, x.classe.unwrap_or_default())}</span></li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
            {move || match releve.get().flatten().filter(|_| vue.get() == Some("releve")) {
                None => ().into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| releve.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Relevé vide" message="Aucun PAI en cours."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="voy-liste voy-liste--simple">
                        {l.into_iter().map(|x| view! {
                            <li class="voy-ligne"><span>{format!("{} {} · {} : {} consigne(s) publiée(s), {}, {} adulte(s) formé(s)",
                                x.prenom, x.nom, x.classe.unwrap_or_default(), x.consignes_publiees,
                                if x.trousse_presente { "trousse présente" } else { "pas de trousse" }, x.adultes_formes)}</span></li>
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
    }
}

// ── Dossier d'un élève ────────────────────────────────────────────────────────────────────────

#[component]
fn Dossier(eleve: Uuid, nom: String, ecriture: Ecriture, version: RwSignal<u32>) -> impl IntoView {
    let pai = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().pai_eleve(eleve).await }
    });
    view! {
        <h4>{nom}</h4>
        {move || match pai.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement du PAI…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| pai.refetch())/> }.into_any(),
            Some(Ok(None)) => view! { <Ouvrir eleve=eleve ecriture=ecriture/> }.into_any(),
            Some(Ok(Some(p))) => view! { <Detail p=p ecriture=ecriture/> }.into_any(),
        }}
    }
}

#[component]
fn Ouvrir(eleve: Uuid, ecriture: Ecriture) -> impl IntoView {
    let origine = RwSignal::new("demande_famille".to_string());
    let echeance = RwSignal::new(String::new());
    let ouvrir = move |_| {
        let o = origine.get_untracked();
        let e = echeance.get_untracked().parse().ok();
        ecriture.lancer(async move {
            session::client()
                .pai_ouvrir(eleve, &o, e)
                .await
                .map(|_| "PAI ouvert : rédigez sa première version.".to_string())
        });
    };
    view! {
        <p>"Pas de PAI pour cet élève."</p>
        <div class="dis-ligne">
            <Selection id="pai-origine" libelle="Origine" valeur=origine options={options(&ORIGINES)}/>
            <ChampTexte id="pai-echeance" libelle="À renouveler le (facultatif)" valeur=echeance genre="date"/>
        </div>
        <Bouton variante=Variante::Primaire on_click=Callback::new(ouvrir)>"Ouvrir le PAI"</Bouton>
    }
}

#[component]
fn Detail(p: PaiDetail, ecriture: Ecriture) -> impl IntoView {
    let id = p.id;
    let cercle = p.lecture == "cercle";
    let retire = p.etat == "retire";
    let courante = version_courante(&p.versions).cloned();
    let a_signer = p.versions.iter().find(|v| v.statut == "a_signer").cloned();
    let en_tete = format!(
        "{}{}{}",
        libelle_etat(&p.etat),
        p.couvert_jusqu
            .map(|d| format!(" · soins couverts jusqu'au {}", date_longue(d)))
            .unwrap_or_default(),
        p.echeance
            .map(|d| format!(" · à renouveler le {}", date_longue(d)))
            .unwrap_or_default()
    );
    let consignes_courantes = courante
        .as_ref()
        .map(|v| v.consignes.clone())
        .unwrap_or_default();
    let numero_courant = courante.as_ref().map(|v| v.version);
    view! {
        <p>{en_tete} {p.soins_suspendus.then(|| view! { <Badge libelle="Soins suspendus : ordonnance échue" ton=TonEtat::Mal/> })}</p>
        {p.versions.iter().map(|v| view! { <Version v=v.clone()/> }).collect_view()}
        {a_signer.filter(|_| !retire).map(|v| view! { <Signer pai=id eleve=p.eleve_id v=v cercle=cercle ecriture=ecriture/> })}
        {p.oppositions.clone().unwrap_or_default().into_iter().map(|o| {
            let oid = o.id;
            let ouverte = o.decision.is_none();
            let texte = format!("Opposition reçue le {} sur la version {} : {}{}", date_longue(o.recue_le), o.version, o.consignes_contestees.join(", "),
                o.decision.as_deref().map(|d| format!(" · {}", libelle(&DECISIONS, d))).unwrap_or_default());
            view! {
                <p>
                    {texte}
                    {(ouverte && cercle).then(|| DECISIONS.iter().map(|(code, l)| view! {
                        <Bouton variante=Variante::Discret on_click=Callback::new(move |_| {
                            ecriture.lancer(async move { session::client().pai_decider(id, oid, code).await.map(|_| "Décision enregistrée.".to_string()) });
                        })>{*l}</Bouton>
                    }).collect_view())}
                </p>
            }
        }).collect_view()}
        {p.reconductions.clone().unwrap_or_default().into_iter().map(|r| view! {
            <p>
                {format!("Reconduit jusqu'au {} ({})", date_longue(r.jusqu_au), libelle(&MOTIFS_RECONDUCTION, &r.motif))}
                {(!r.revue && cercle).then(|| view! {
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
                        ecriture.lancer(async move { session::client().pai_revoir(id).await.map(|_| "Revue du médecin enregistrée.".to_string()) });
                    })>"Revue par le médecin"</Bouton>
                })}
            </p>
        }).collect_view()}
        {(cercle && !retire).then(|| view! {
            <NouvelleVersion pai=id ecriture=ecriture/>
            <Ordonnance pai=id ecriture=ecriture/>
            {numero_courant.map(|n| view! { <Opposer pai=id eleve=p.eleve_id version=n consignes=consignes_courantes.clone() ecriture=ecriture/> })}
            <Gestion pai=id ecriture=ecriture/>
        })}
    }
}

#[component]
fn Version(v: VersionPai) -> impl IntoView {
    let titre = format!(
        "Version {} ({}) · {}{}{}",
        v.version,
        libelle_statut_version(&v.statut),
        libelle(&SORTIES, &v.sorties),
        if v.ordonnance_requise {
            " · ordonnance requise"
        } else {
            ""
        },
        if v.medecin_externe {
            " · médecin extérieur"
        } else {
            ""
        }
    );
    let attendues = parties_attendues(&v);
    let ouverte = v.statut == "a_signer";
    view! {
        <h5>{titre}</h5>
        <ul class="voy-liste voy-liste--simple">
            {v.consignes.into_iter().map(|c| view! {
                <li class="voy-ligne">
                    <span>{format!("{} · {}", c.libelle, c.audiences.join(", "))}</span>
                    {(c.suspendue == Some(true)).then(|| view! { <Badge libelle="Suspendue par une opposition" ton=TonEtat::Mal/> })}
                </li>
            }).collect_view()}
        </ul>
        {v.signatures.into_iter().map(|s| view! {
            <p>{format!("Signé · {}{}{}", libelle(&PARTIES, &s.partie),
                s.signataire_nom.map(|n| format!(" · {n}")).unwrap_or_default(),
                if s.mode == "document" { " (sur document)" } else { "" })}</p>
        }).collect_view()}
        {(ouverte && !attendues.is_empty()).then(|| view! { <p>{format!("Attendu : {attendues}")}</p> })}
    }
}

fn responsables(eleve: Uuid) -> LocalResource<Vec<(String, String)>> {
    LocalResource::new(move || async move {
        session::client()
            .responsables_eleve(eleve)
            .await
            .map(|l| {
                l.into_iter()
                    .filter(|r| r.autorite_parentale)
                    .map(|r| {
                        (
                            r.personne.id.to_string(),
                            format!(
                                "{} {}",
                                r.personne.prenom.unwrap_or_default(),
                                r.personne.nom
                            ),
                        )
                    })
                    .collect()
            })
            .unwrap_or_default()
    })
}

#[component]
fn Signer(
    pai: Uuid,
    eleve: Uuid,
    v: VersionPai,
    cercle: bool,
    ecriture: Ecriture,
) -> impl IntoView {
    let partie = RwSignal::new("medecin".to_string());
    let document = RwSignal::new(false);
    let date = RwSignal::new(aujourdhui().to_string());
    let nom = RwSignal::new(String::new());
    let titulaire = RwSignal::new(String::new());
    let titulaires = responsables(eleve);
    let numero = v.version;
    let empreinte = v.empreinte;
    let signer = move |_| {
        let sur_document = document.get_untracked();
        let s = SignatureSaisie {
            version: numero,
            empreinte: empreinte.clone(),
            partie: partie.get_untracked(),
            date_document: sur_document
                .then(|| date.get_untracked().parse().ok())
                .flatten(),
            signataire_nom: sur_document.then(|| nom.get_untracked()),
            personne_id: titulaire.get_untracked().parse().ok(),
        };
        if sur_document && s.date_document.is_none() {
            return ecriture
                .erreur
                .set(Some("Indiquez la date du document signé.".into()));
        }
        ecriture.lancer(async move {
            session::client()
                .pai_signer(pai, &s)
                .await
                .map(|_| "Signature enregistrée.".to_string())
        });
    };
    view! {
        <div class="dis-ligne">
            <Selection id="pai-partie" libelle="Signer en tant que" valeur=partie options={options(&PARTIES)}/>
            {cercle.then(|| view! { <Case id="pai-document" libelle="D'après un document signé" coche=document/> })}
        </div>
        {move || document.get().then(|| view! {
            <div class="dis-ligne">
                <ChampTexte id="pai-doc-date" libelle="Daté du" valeur=date genre="date"/>
                <ChampTexte id="pai-doc-nom" libelle="Nom du signataire" valeur=nom/>
                {move || (partie.get() == "titulaire").then(|| titulaires.get().map(|l| view! {
                    <Selection id="pai-doc-titulaire" libelle="Responsable signataire" valeur=titulaire
                        options={std::iter::once((String::new(), "Choisir".to_string())).chain(l).collect::<Vec<_>>()}/>
                }))}
            </div>
        })}
        <Bouton variante=Variante::Primaire on_click=Callback::new(signer)>{format!("Signer la version {numero}")}</Bouton>
    }
}

#[component]
fn NouvelleVersion(pai: Uuid, ecriture: Ecriture) -> impl IntoView {
    let ouvert = RwSignal::new(false);
    let catalogue =
        LocalResource::new(|| async { session::client().sante_consignes_catalogue().await });
    view! {
        <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.update(|o| *o = !*o))>"Rédiger une nouvelle version"</Bouton>
        {move || ouvert.get().then(|| match catalogue.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement des mesures…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| catalogue.refetch())/> }.into_any(),
            Some(Ok(c)) => view! { <Redaction pai=pai catalogue=c ecriture=ecriture/> }.into_any(),
        })}
    }
}

#[component]
fn Redaction(pai: Uuid, catalogue: Vec<EntreeConsigne>, ecriture: Ecriture) -> impl IntoView {
    let sorties = RwSignal::new("avec_nuitee".to_string());
    let ordonnance = RwSignal::new(false);
    let externe = RwSignal::new(false);
    let choix: Vec<(EntreeConsigne, RwSignal<bool>)> = catalogue
        .into_iter()
        .map(|c| (c, RwSignal::new(false)))
        .collect();
    let pour_envoi = choix.clone();
    let creer = move |_| {
        let v = VersionSaisie {
            sorties: sorties.get_untracked(),
            ordonnance_requise: ordonnance.get_untracked(),
            medecin_externe: externe.get_untracked(),
            consignes: pour_envoi
                .iter()
                .filter(|(_, s)| s.get_untracked())
                .map(|(c, _)| ConsigneSaisie {
                    code: c.code.clone(),
                    audiences: c.audiences.clone(),
                })
                .collect(),
        };
        ecriture.lancer(async move {
            session::client()
                .pai_version(pai, &v)
                .await
                .map(|_| "Version créée : elle attend les signatures.".to_string())
        });
    };
    view! {
        <div class="dis-ligne">
            <Selection id="pai-sorties" libelle="Sorties" valeur=sorties options={options(&SORTIES)}/>
            <Case id="pai-ordonnance-requise" libelle="Ordonnance requise" coche=ordonnance/>
            <Case id="pai-externe" libelle="Médecin extérieur" coche=externe/>
        </div>
        <fieldset>
            <legend>"Mesures publiées aux adultes"</legend>
            {choix.into_iter().map(|(c, s)| view! { <Case id=format!("pai-mesure-{}", c.code) libelle=c.libelle coche=s/> }).collect_view()}
        </fieldset>
        <Bouton variante=Variante::Primaire on_click=Callback::new(creer)>"Créer la version"</Bouton>
    }
}

#[component]
fn Ordonnance(pai: Uuid, ecriture: Ecriture) -> impl IntoView {
    let recue = RwSignal::new(aujourdhui().to_string());
    let echeance = RwSignal::new(String::new());
    let enregistrer = move |_| {
        let (Ok(r), Ok(e)) = (
            recue.get_untracked().parse(),
            echeance.get_untracked().parse(),
        ) else {
            return ecriture
                .erreur
                .set(Some("Indiquez les deux dates de l'ordonnance.".into()));
        };
        ecriture.lancer(async move {
            session::client()
                .pai_ordonnance(pai, r, e)
                .await
                .map(|_| "Ordonnance enregistrée.".to_string())
        });
    };
    view! {
        <h5>"Ordonnance"</h5>
        <div class="dis-ligne">
            <ChampTexte id="pai-ord-recue" libelle="Reçue le" valeur=recue genre="date"/>
            <ChampTexte id="pai-ord-echeance" libelle="Valable jusqu'au" valeur=echeance genre="date"/>
        </div>
        <Bouton variante=Variante::Secondaire on_click=Callback::new(enregistrer)>"Enregistrer l'ordonnance"</Bouton>
    }
}

#[component]
fn Opposer(
    pai: Uuid,
    eleve: Uuid,
    version: i32,
    consignes: Vec<ent_web_api::ConsignePai>,
    ecriture: Ecriture,
) -> impl IntoView {
    let titulaires = responsables(eleve);
    let personne = RwSignal::new(String::new());
    let recue = RwSignal::new(aujourdhui().to_string());
    let choix: Vec<(String, String, RwSignal<bool>)> = consignes
        .into_iter()
        .map(|c| (c.code, c.libelle, RwSignal::new(false)))
        .collect();
    let pour_envoi = choix.clone();
    let enregistrer = move |_| {
        let (Ok(p), Ok(r)) = (
            personne.get_untracked().parse(),
            recue.get_untracked().parse(),
        ) else {
            return ecriture.erreur.set(Some(
                "Indiquez le responsable et la date de réception.".into(),
            ));
        };
        let o = OppositionSaisie {
            version,
            personne_id: p,
            recue_le: r,
            consignes_contestees: pour_envoi
                .iter()
                .filter(|x| x.2.get_untracked())
                .map(|x| x.0.clone())
                .collect(),
        };
        ecriture.lancer(async move {
            session::client()
                .pai_opposer(pai, &o)
                .await
                .map(|_| "Opposition enregistrée.".to_string())
        });
    };
    view! {
        <h5>"Opposition d'un responsable"</h5>
        <div class="dis-ligne">
            {move || titulaires.get().map(|l| view! {
                <Selection id="pai-opp-personne" libelle="Responsable" valeur=personne
                    options={std::iter::once((String::new(), "Choisir".to_string())).chain(l).collect::<Vec<_>>()}/>
            })}
            <ChampTexte id="pai-opp-date" libelle="Reçue le" valeur=recue genre="date"/>
        </div>
        {choix.into_iter().map(|(code, libelle, s)| view! { <Case id=format!("pai-opp-{code}") libelle=libelle coche=s/> }).collect_view()}
        <Bouton variante=Variante::Secondaire on_click=Callback::new(enregistrer)>"Enregistrer l'opposition"</Bouton>
    }
}

#[component]
fn Gestion(pai: Uuid, ecriture: Ecriture) -> impl IntoView {
    let jusqu_au = RwSignal::new(String::new());
    let motif = RwSignal::new("rentree".to_string());
    let retrait = RwSignal::new("fin_de_besoin".to_string());
    let confirmer = RwSignal::new(false);
    let reconduire = move |_| {
        let Ok(d) = jusqu_au.get_untracked().parse() else {
            return ecriture
                .erreur
                .set(Some("Indiquez la date de fin de la reconduction.".into()));
        };
        let m = motif.get_untracked();
        ecriture.lancer(async move {
            session::client()
                .pai_reconduire(pai, d, &m)
                .await
                .map(|_| "PAI reconduit provisoirement.".to_string())
        });
    };
    view! {
        <h5>"Reconduction provisoire"</h5>
        <div class="dis-ligne">
            <ChampTexte id="pai-rec-fin" libelle="Jusqu'au" valeur=jusqu_au genre="date"/>
            <Selection id="pai-rec-motif" libelle="Motif" valeur=motif options={options(&MOTIFS_RECONDUCTION)}/>
        </div>
        <Bouton variante=Variante::Secondaire on_click=Callback::new(reconduire)>"Reconduire"</Bouton>
        <h5>"Retrait du PAI"</h5>
        <Selection id="pai-retrait-motif" libelle="Motif du retrait" valeur=retrait options={options(&MOTIFS_RETRAIT)}/>
        <Bouton variante=Variante::Danger on_click=Callback::new(move |_| confirmer.set(true))>"Retirer le PAI"</Bouton>
        <Confirmation ouvert=confirmer id="pai-retrait-confirmer" titre="Retirer ce PAI ?" message="Ses mesures ne seront plus publiées aux adultes." libelle_confirmer="Retirer" danger=true
            on_confirmer=Callback::new(move |_| {
                let m = retrait.get_untracked();
                ecriture.lancer(async move { session::client().pai_retirer(pai, &m).await.map(|_| "PAI retiré.".to_string()) });
            })/>
    }
}
