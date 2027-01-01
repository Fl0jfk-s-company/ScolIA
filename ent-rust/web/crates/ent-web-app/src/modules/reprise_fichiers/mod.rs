//! `/web/imports/reprise` : reprendre les données d'un ancien logiciel à partir de ses tableurs.
//! On choisit le type de données, on associe les colonnes, on fait un essai à blanc, puis on
//! reprend. Les élèves et les personnels passent ensuite par leur import habituel. Aucune règle
//! ici : le serveur (droit `imports.appliquer`) lit, rapproche et décide.

pub mod modele;

use ent_types::inscriptions::{ImportBody, LotImportDto};
use ent_types::personnels::{ImportPersonnelBody, ResultatImportPersonnelDto};
use ent_types::reprise_fichiers::*;
use ent_web_ui::{
    AccesRefuse, Alerte, Bouton, Case, ChampTexte, EnTetePage, Niveau, Selection, Squelette,
    Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::modules::import_siecle::octets_choisis;
use crate::noyau::coquille::use_droits;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

#[component]
pub fn PageReprise() -> impl IntoView {
    let droits = use_droits();
    let ctx = session::use_session();
    view! {
        <Title text="Reprendre un ancien logiciel"/>
        <EnTetePage
            surtitre="Démarrage de l'établissement".to_string()
            titre="Reprendre les données d'un ancien logiciel".to_string()
            sous_titre="Exportez un tableur depuis votre ancien logiciel, associez ses colonnes, puis faites un essai à blanc : rien n'est enregistré avant votre validation, et une reprise s'annule.".to_string()
        />
        {move || match ctx.moi.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ctx.moi.refetch())/> }.into_any(),
            Some(Ok(_)) if !droits.get().personnel => view! { <AccesRefuse message="Cette page est réservée au personnel."/> }.into_any(),
            Some(Ok(_)) => view! { <Assistant/><Historique/> }.into_any(),
        }}
    }
}

/// Ce que le serveur a répondu à la dernière demande.
#[derive(Clone, Default)]
struct Ecran {
    rapport: RwSignal<Option<RapportLot>>,
    converti: RwSignal<Option<Converti>>,
    eleves: RwSignal<Option<LotImportDto>>,
    personnels: RwSignal<Option<ResultatImportPersonnelDto>>,
}

impl Ecran {
    fn effacer(&self) {
        self.rapport.set(None);
        self.converti.set(None);
        self.eleves.set(None);
        self.personnels.set(None);
    }
}

impl Copy for Ecran {}

#[component]
fn Assistant() -> impl IntoView {
    let type_ = RwSignal::new("eleves".to_string());
    let source = RwSignal::new("charlemagne".to_string());
    let fichier = NodeRef::<leptos::html::Input>::new();
    let lu = RwSignal::new(None::<(String, String)>);
    let colonnes = RwSignal::new(None::<ColonnesLues>);
    let choix = RwSignal::new(Vec::<(&'static str, RwSignal<String>)>::new());
    let traductions = RwSignal::new(Vec::<ValeurTraduite>::new());
    let nom_seul = RwSignal::new(false);
    let ecran = Ecran::default();
    let ecr = Ecriture::nouveau(Callback::new(|_| {}));

    // Changer de type ou de source remet tout à plat : les colonnes proposées en dépendent.
    Effect::new(move |_| {
        type_.track();
        source.track();
        colonnes.set(None);
        ecran.effacer();
    });

    let lire = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let Some(champ) = fichier.get_untracked() else {
            return;
        };
        let (domaine_choisi, source_choisie) = (type_.get_untracked(), source.get_untracked());
        ecran.effacer();
        colonnes.set(None);
        ecr.lancer(async move {
            let (nom, octets) = octets_choisis(&champ)
                .await
                .map_err(ent_web_api::ApiError::Decodage)?
                .ok_or_else(|| ent_web_api::ApiError::Decodage("Choisissez un fichier.".into()))?;
            let contenu = modele::texte(&octets);
            let c = session::client()
                .reprise_colonnes(&LireColonnesBody {
                    domaine: domaine_choisi.clone(),
                    source: source_choisie,
                    contenu: contenu.clone(),
                })
                .await?;
            let Some(d) = domaine(&domaine_choisi) else {
                return Err(ent_web_api::ApiError::Decodage("Type inconnu.".into()));
            };
            choix.set(
                d.champs
                    .iter()
                    .map(|ch| {
                        let initiale = c
                            .correspondance
                            .colonnes
                            .iter()
                            .find(|a| a.champ == ch.code)
                            .map(|a| a.colonne.clone())
                            .unwrap_or_default();
                        (ch.code, RwSignal::new(initiale))
                    })
                    .collect(),
            );
            traductions.set(c.correspondance.valeurs.clone());
            lu.set(Some((nom, contenu)));
            let n = c.lignes;
            colonnes.set(Some(c));
            Ok(format!("{n} ligne(s) lue(s). Vérifiez les colonnes."))
        });
    };

    let corps = move || {
        let (nom_fichier, contenu) = lu.get_untracked().unwrap_or_default();
        EssaiBody {
            domaine: type_.get_untracked(),
            source: source.get_untracked(),
            nom_fichier,
            contenu,
            correspondance: Correspondance {
                colonnes: choix
                    .get_untracked()
                    .into_iter()
                    .filter_map(|(champ, v)| {
                        let colonne = v.get_untracked();
                        (!colonne.is_empty()).then(|| ColonneAssociee {
                            champ: champ.to_string(),
                            colonne,
                        })
                    })
                    .collect(),
                valeurs: traductions.get_untracked(),
            },
            nom_seul_accepte: nom_seul.get_untracked(),
        }
    };

    let essayer = move |_| {
        let b = corps();
        ecran.effacer();
        ecr.lancer(async move {
            if domaine(&b.domaine).is_some_and(|d| d.conversion) {
                let c = session::client().reprise_convertir(&b).await?;
                if b.domaine == "eleves" {
                    let lot = session::client()
                        .previsualiser_import(&ImportBody {
                            nom_fichier: b.nom_fichier.clone(),
                            contenu: c.contenu.clone(),
                            tous_responsables_legaux: false,
                        })
                        .await?;
                    ecran.eleves.set(Some(lot));
                } else {
                    let r = session::client()
                        .importer_personnel(&ImportPersonnelBody {
                            contenu: c.contenu.clone(),
                            ..Default::default()
                        })
                        .await?;
                    ecran.personnels.set(Some(r));
                }
                ecran.converti.set(Some(c));
            } else {
                ecran
                    .rapport
                    .set(Some(session::client().reprise_essai(&b).await?));
            }
            Ok("Essai terminé : rien n'a encore été enregistré.".to_string())
        });
    };

    let types: Vec<(String, String)> = DOMAINES
        .iter()
        .map(|d| (d.code.into(), d.libelle.into()))
        .collect();
    let sources: Vec<(String, String)> = SOURCES
        .iter()
        .map(|(c, l)| ((*c).into(), (*l).into()))
        .collect();
    view! {
        <RetourEcriture ecriture=ecr/>
        <section class="fgc-section" aria-labelledby="rf-fichier-titre">
            <h2 id="rf-fichier-titre" class="vs-section-titre">"1. Le fichier"</h2>
            <form class="fgc-formulaire" on:submit=lire>
                <Selection id="rf-type" libelle="Données à reprendre" valeur=type_ options=types/>
                <Selection id="rf-source" libelle="Logiciel d'origine" valeur=source options=sources/>
                {move || domaine(&type_.get()).map(|d| {
                    let modele_tableur = modele::adresse_csv(&ent_types::reprise_fichiers::modele_csv(d));
                    let dictionnaire = modele::adresse_csv(&ent_types::reprise_fichiers::dictionnaire_csv(d));
                    view! {
                        <p class="ui-aide">
                            "Pas de fichier exportable ? "
                            <a href=modele_tableur download=format!("modele_{}.csv", d.code)>"Télécharger le modèle à remplir"</a>
                            " et "
                            <a href=dictionnaire download=format!("dictionnaire_{}.csv", d.code)>"le dictionnaire des colonnes"</a>
                            "."
                        </p>
                    }
                })}
                <label for="rf-fichier">"Tableur au format CSV (8 Mo au plus)"</label>
                <input id="rf-fichier" type="file" accept=".csv,.txt,.tsv,text/csv,text/plain" node_ref=fichier/>
                <div class="fgc-actions"><Bouton soumettre=true en_cours=ecr.en_cours>"Lire les colonnes"</Bouton></div>
            </form>
        </section>
        {move || colonnes.get().map(|c| view! { <Colonnes lues=c choix=choix traductions=traductions type_=type_.get_untracked() nom_seul=nom_seul/> })}
        {move || colonnes.get().is_some().then(|| view! {
            <div class="fgc-actions">
                <Bouton en_cours=ecr.en_cours on_click=Callback::new(essayer)>"Faire un essai à blanc"</Bouton>
            </div>
        })}
        {move || ecran.converti.get().map(|c| view! { <Ecartees lignes=c.ecarts titre="Lignes incomplètes laissées de côté"/> })}
        {move || ecran.eleves.get().map(|l| view! { <crate::modules::import_eleves::Apercu lot=l courant=ecran.eleves/> })}
        {move || ecran.personnels.get().map(|r| view! { <Personnels resultat=r ecran=ecran/> })}
        {move || ecran.rapport.get().map(|r| view! { <Rapport rapport=r courant=ecran.rapport/> })}
    }
}

#[component]
fn Colonnes(
    lues: ColonnesLues,
    choix: RwSignal<Vec<(&'static str, RwSignal<String>)>>,
    traductions: RwSignal<Vec<ValeurTraduite>>,
    type_: String,
    nom_seul: RwSignal<bool>,
) -> impl IntoView {
    let Some(d) = domaine(&type_) else {
        return ().into_any();
    };
    let options: Vec<(String, String)> =
        std::iter::once((String::new(), "— non repris —".to_string()))
            .chain(lues.colonnes.iter().enumerate().map(|(i, t)| {
                let exemple = lues
                    .exemples
                    .iter()
                    .filter_map(|l| l.get(i))
                    .find(|v| !v.is_empty())
                    .map(|v| format!(" (ex. {})", v.chars().take(30).collect::<String>()))
                    .unwrap_or_default();
                (t.clone(), format!("{t}{exemple}"))
            }))
            .collect();
    let champs = choix
        .get_untracked()
        .into_iter()
        .filter_map(|(code, v)| d.champs.iter().find(|c| c.code == code).map(|c| (c, v)))
        .map(|(c, v)| {
            let libelle = if c.obligatoire { format!("{} (obligatoire)", c.libelle) } else { c.libelle.to_string() };
            view! { <Selection id=format!("rf-col-{}", c.code) libelle=libelle valeur=v options=options.clone()/> }
        })
        .collect_view();
    let champ = RwSignal::new(
        d.champs
            .first()
            .map(|c| c.code.to_string())
            .unwrap_or_default(),
    );
    let avant = RwSignal::new(String::new());
    let apres = RwSignal::new(String::new());
    let ajouter = move |_| {
        let (s, c) = (avant.get_untracked(), apres.get_untracked());
        if s.trim().is_empty() || c.trim().is_empty() {
            return;
        }
        traductions.update(|t| {
            t.push(ValeurTraduite {
                champ: champ.get_untracked(),
                valeur_source: s.trim().to_string(),
                valeur_cible: c.trim().to_string(),
            })
        });
        avant.set(String::new());
        apres.set(String::new());
    };
    let cibles: Vec<(String, String)> = d
        .champs
        .iter()
        .map(|c| (c.code.into(), c.libelle.into()))
        .collect();
    let eleve = d.sujet == Sujet::Eleve;
    view! {
        <section class="fgc-section" aria-labelledby="rf-colonnes-titre">
            <h2 id="rf-colonnes-titre" class="vs-section-titre">"2. Les colonnes"</h2>
            <div class="fgc-formulaire">{champs}</div>
            <details>
                <summary>"Traduire des valeurs de l'ancien logiciel (facultatif)"</summary>
                <ul>
                    {move || traductions.get().into_iter().enumerate().map(|(i, t)| view! {
                        <li>
                            {format!("« {} » devient « {} »", t.valeur_source, t.valeur_cible)}" "
                            <Bouton variante=Variante::Discret on_click=Callback::new(move |_| traductions.update(|v| { if i < v.len() { v.remove(i); } }))>"Retirer"</Bouton>
                        </li>
                    }).collect_view()}
                </ul>
                <Selection id="rf-trad-champ" libelle="Champ" valeur=champ options=cibles/>
                <ChampTexte id="rf-trad-avant" libelle="Valeur dans le fichier" valeur=avant/>
                <ChampTexte id="rf-trad-apres" libelle="Valeur voulue" valeur=apres/>
                <Bouton variante=Variante::Secondaire on_click=Callback::new(ajouter)>"Ajouter la traduction"</Bouton>
            </details>
            {eleve.then(|| view! {
                <Case id="rf-nom-seul" libelle="Sans INE ni date de naissance, accepter un nom et un prénom portés par un seul élève".to_string() coche=nom_seul/>
            })}
        </section>
    }
    .into_any()
}

#[component]
fn Ecartees(lignes: Vec<LigneEcart>, titre: &'static str) -> impl IntoView {
    (!lignes.is_empty()).then(|| {
        let adresse = modele::adresse_csv(&modele::ecarts_csv(&lignes));
        let montrees = lignes
            .iter()
            .take(100)
            .map(|l| view! { <tr><td>{l.numero}</td><td>{l.personne.clone()}</td><td>{l.motif.clone()}</td></tr> })
            .collect_view();
        view! {
            <section class="fgc-section">
                <h3>{titre}</h3>
                <p><a href=adresse download="ecarts.csv">"Télécharger la liste (tableur)"</a></p>
                <table>
                    <caption class="ui-sr">{titre}</caption>
                    <thead><tr><th scope="col">"Ligne"</th><th scope="col">"Personne"</th><th scope="col">"Motif"</th></tr></thead>
                    <tbody>{montrees}</tbody>
                </table>
            </section>
        }
    })
}

#[component]
fn Personnels(resultat: ResultatImportPersonnelDto, ecran: Ecran) -> impl IntoView {
    let ecr = Ecriture::nouveau(Callback::new(|_| {}));
    let creer = move |_| {
        let Some(c) = ecran.converti.get_untracked() else {
            return;
        };
        ecr.lancer(async move {
            let r = session::client()
                .importer_personnel(&ImportPersonnelBody {
                    contenu: c.contenu,
                    appliquer: true,
                    ..Default::default()
                })
                .await?;
            let n = r.crees;
            ecran.personnels.set(Some(r));
            Ok(format!("{n} personne(s) créée(s)."))
        });
    };
    let lignes = resultat
        .lignes
        .iter()
        .filter(|l| l.statut == "erreur" || l.statut == "a_verifier")
        .map(|l| view! { <li>{format!("Ligne {} · {} {} : {}", l.ligne, l.prenom, l.nom, l.detail)}</li> })
        .collect_view();
    let a_creer = resultat
        .lignes
        .iter()
        .filter(|l| l.statut == "a_creer")
        .count();
    view! {
        <RetourEcriture ecriture=ecr/>
        <section class="fgc-section">
            <h2 class="vs-section-titre">"Personnels"</h2>
            <p>{if resultat.applique {
                format!("{} créés, {} déjà présents, {} à vérifier, {} en erreur.", resultat.crees, resultat.deja_presents, resultat.a_verifier, resultat.erreurs)
            } else {
                format!("{a_creer} à créer, {} déjà présents, {} à vérifier, {} en erreur.", resultat.deja_presents, resultat.a_verifier, resultat.erreurs)
            }}</p>
            <ul>{lignes}</ul>
            {(!resultat.applique && a_creer > 0).then(|| view! {
                <Bouton en_cours=ecr.en_cours on_click=Callback::new(creer)>"Créer ces personnes"</Bouton>
            })}
        </section>
    }
}

#[component]
fn Rapport(rapport: RapportLot, courant: RwSignal<Option<RapportLot>>) -> impl IntoView {
    let ecr = Ecriture::nouveau(Callback::new(|_| {}));
    let comparaison = RwSignal::new(None::<ComparaisonAbsences>);
    let lot = rapport.lot.clone();
    let (id, statut) = (lot.id, lot.statut.clone());
    let confirme = RwSignal::new(false);
    let confirme_annuler = RwSignal::new(false);
    let appliquer = move |_| {
        ecr.lancer(async move {
            let r = session::client().reprise_appliquer(id).await?;
            let n = r.lot.pretes;
            courant.set(Some(r));
            Ok(format!("{n} ligne(s) reprise(s)."))
        });
    };
    let annuler = move |_| {
        ecr.lancer(async move {
            courant.set(Some(session::client().reprise_annuler(id).await?));
            Ok("Reprise annulée.".to_string())
        });
    };
    let comparer = move |_| {
        ecr.lancer(async move {
            comparaison.set(Some(session::client().reprise_comparer_absences(id).await?));
            Ok("Comparaison faite.".to_string())
        });
    };
    let totaux = rapport
        .totaux
        .iter()
        .map(|t| {
            view! {
                <tr>
                    <td>{t.mois.clone()}</td><td>{t.lignes}</td><td>{t.personnes}</td>
                    <td>{t.nombre.map(|n| format!("{n}")).unwrap_or_default()}</td>
                </tr>
            }
        })
        .collect_view();
    let absences = lot.domaine == "absences" && statut != "annule";
    view! {
        <RetourEcriture ecriture=ecr/>
        <section class="fgc-section" aria-labelledby="rf-rapport">
            <h2 id="rf-rapport" class="vs-section-titre">{format!("3. Rapport : {}", lot.nom_fichier)}</h2>
            <p>
                <strong>{lot.pretes}</strong>" ligne(s) prête(s) · "<strong>{lot.ecarts}</strong>" écart(s) · "
                <strong>{lot.doublons}</strong>" déjà reprise(s) ou répétée(s) · "{modele::libelle_statut(&statut)}
            </p>
            <table>
                <caption>"Totaux à rapprocher de l'ancien logiciel"</caption>
                <thead><tr><th scope="col">"Mois ou année"</th><th scope="col">"Lignes"</th><th scope="col">"Personnes"</th><th scope="col">"Somme"</th></tr></thead>
                <tbody>{totaux}</tbody>
            </table>
            <Ecartees lignes=rapport.lignes.clone() titre="Lignes écartées"/>
            {(lot.ecarts + lot.doublons > 500 && !rapport.lignes.is_empty()).then(|| view! {
                <p>"Les 500 premières lignes écartées sont listées."</p>
            })}
            {(statut != "annule" && lot.pretes > 0).then(|| view! { <LignesDuLot lot=id/> })}
            {(statut == "essai" && lot.pretes > 0).then(|| view! {
                <Case id="rf-confirme" libelle=format!("J'ai relu le rapport : reprendre {} ligne(s)", lot.pretes) coche=confirme/>
                <Bouton en_cours=ecr.en_cours desactive=Signal::derive(move || !confirme.get()) on_click=Callback::new(appliquer)>"Reprendre"</Bouton>
            })}
            {(statut == "essai").then(|| view! {
                <Bouton variante=Variante::Secondaire en_cours=ecr.en_cours on_click=Callback::new(annuler)>"Abandonner cet essai"</Bouton>
            })}
            {(statut == "applique").then(|| view! {
                <Case id="rf-confirme-annuler" libelle=format!("Effacer de ScolIA les {} ligne(s) de cette reprise", lot.pretes) coche=confirme_annuler/>
                <Bouton variante=Variante::Secondaire en_cours=ecr.en_cours desactive=Signal::derive(move || !confirme_annuler.get()) on_click=Callback::new(annuler)>"Annuler cette reprise"</Bouton>
            })}
            {absences.then(|| view! {
                <Bouton variante=Variante::Secondaire en_cours=ecr.en_cours on_click=Callback::new(comparer)>"Comparer avec l'appel fait dans ScolIA"</Bouton>
            })}
            {move || comparaison.get().map(|c| {
                if c.du.is_none() {
                    return view! { <Alerte niveau=Niveau::Info titre="Aucune absence à comparer."/> }.into_any();
                }
                let lignes = c.ecarts.iter().take(200).map(|e| view! {
                    <tr><td>{e.jour.clone()}</td><td>{e.eleve.clone()}</td><td>{modele::libelle_cote(&e.cote)}</td></tr>
                }).collect_view();
                view! {
                    <p>{format!("Du {} au {} : {} concordance(s), {} écart(s).", c.du.clone().unwrap_or_default(), c.au.clone().unwrap_or_default(), c.concordantes, c.total)}</p>
                    <table>
                        <caption class="ui-sr">"Écarts avec l'appel fait dans ScolIA"</caption>
                        <thead><tr><th scope="col">"Jour"</th><th scope="col">"Élève"</th><th scope="col">"Écart"</th></tr></thead>
                        <tbody>{lignes}</tbody>
                    </table>
                }.into_any()
            })}
        </section>
    }
}

/// Ce que le serveur a compris du fichier, page par page.
#[component]
fn LignesDuLot(lot: Uuid) -> impl IntoView {
    let lignes = RwSignal::new(None::<Vec<LigneLot>>);
    let decalage = RwSignal::new(0_usize);
    let ecr = Ecriture::nouveau(Callback::new(|_| {}));
    let aller = move |d: usize| {
        ecr.lancer(async move {
            let l = session::client().reprise_lignes(lot, d).await?;
            let n = l.len();
            decalage.set(d);
            lignes.set(Some(l));
            Ok(format!("{n} ligne(s) affichée(s)."))
        });
    };
    const PAGE: usize = 100;
    view! {
        <RetourEcriture ecriture=ecr/>
        {move || match lignes.get() {
            None => view! {
                <Bouton variante=Variante::Secondaire en_cours=ecr.en_cours on_click=Callback::new(move |_| aller(0))>"Voir les lignes comprises"</Bouton>
            }.into_any(),
            Some(l) => {
                let (d, pleine) = (decalage.get(), l.len() == PAGE);
                let corps = l.into_iter().map(|x| view! {
                    <tr>
                        <td>{x.numero}</td><td>{x.personne}</td><td>{modele::quand(&x.donnee)}</td>
                        <td>{x.donnee.libelle.unwrap_or_default()}</td>
                        <td>{modele::valeur(x.donnee.valeur, x.donnee.nombre)}</td>
                        <td>{x.donnee.detail.unwrap_or_default()}</td>
                    </tr>
                }).collect_view();
                view! {
                    <table>
                        <caption>"Lignes comprises"</caption>
                        <thead><tr><th scope="col">"Ligne"</th><th scope="col">"Personne"</th><th scope="col">"Quand"</th><th scope="col">"Intitulé"</th><th scope="col">"Valeur"</th><th scope="col">"Détail"</th></tr></thead>
                        <tbody>{corps}</tbody>
                    </table>
                    <div class="fgc-actions">
                        {(d > 0).then(|| view! { <Bouton variante=Variante::Secondaire en_cours=ecr.en_cours on_click=Callback::new(move |_| aller(d.saturating_sub(PAGE)))>"Précédentes"</Bouton> })}
                        {pleine.then(|| view! { <Bouton variante=Variante::Secondaire en_cours=ecr.en_cours on_click=Callback::new(move |_| aller(d + PAGE))>"Suivantes"</Bouton> })}
                    </div>
                }.into_any()
            }
        }}
    }
}

/// Les reprises passées (on en rouvre une pour la reprendre ou l'annuler) et l'historique d'un élève.
#[component]
fn Historique() -> impl IntoView {
    let lots = LocalResource::new(|| async { session::client().reprise_lots().await });
    let ouvert = RwSignal::new(None::<RapportLot>);
    let ecr = Ecriture::nouveau(Callback::new(|_| {}));
    let ouvrir = move |id: Uuid| {
        ecr.lancer(async move {
            ouvert.set(Some(session::client().reprise_rapport(id).await?));
            Ok("Rapport ouvert.".to_string())
        });
    };
    view! {
        <section class="fgc-section" aria-labelledby="rf-passees">
            <h2 id="rf-passees" class="vs-section-titre">"Reprises précédentes"</h2>
            // Les élèves et responsables passent par leur propre import : c'est là qu'on les retrouve et les défait.
            <p><a href="/web/imports/eleves">"Les imports d'élèves se retrouvent et se défont sur leur page"</a></p>
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| lots.refetch())>"Actualiser la liste"</Bouton>
            {move || match lots.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| lots.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <p>"Aucune reprise pour l'instant."</p> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul>
                        {l.into_iter().map(|x| {
                            let id = x.id;
                            let nom = domaine(&x.domaine).map_or(x.domaine.clone(), |d| d.libelle.to_string());
                            view! {
                                <li>
                                    {format!("{} · {} · {} · {} ligne(s) · {} ", x.cree_le.chars().take(10).collect::<String>(), nom, x.nom_fichier, x.pretes, modele::libelle_statut(&x.statut))}
                                    <Bouton variante=Variante::Discret on_click=Callback::new(move |_| ouvrir(id))>"Ouvrir"</Bouton>
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
            <RetourEcriture ecriture=ecr/>
            {move || ouvert.get().map(|r| view! { <Rapport rapport=r courant=ouvert/> })}
        </section>
        <DossierRepris/>
    }
}

#[component]
fn DossierRepris() -> impl IntoView {
    let recherche = RwSignal::new(String::new());
    let trouves = RwSignal::new(Vec::<(Uuid, String)>::new());
    let lignes = RwSignal::new(None::<(String, Vec<LigneHistorique>)>);
    let ecr = Ecriture::nouveau(Callback::new(|_| {}));
    let chercher = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let q = recherche.get_untracked().trim().to_string();
        if q.is_empty() {
            ecr.manque("Saisissez un nom à chercher.");
            return;
        }
        ecr.lancer(async move {
            let f = ent_web_api::FiltreListeEleves {
                q,
                classe: String::new(),
                statut: String::new(),
                pastille: String::new(),
                limite: 20,
                decalage: 0,
            };
            let l = session::client().eleves_liste(&f).await?;
            let n = l.eleves.len();
            trouves.set(
                l.eleves
                    .into_iter()
                    .map(|e| (e.id, format!("{} {}", e.nom, e.prenom)))
                    .collect(),
            );
            lignes.set(None);
            Ok(format!("{n} élève(s) trouvé(s)."))
        });
    };
    let voir = move |id: Uuid, nom: String| {
        ecr.lancer(async move {
            let h = session::client().reprise_historique(id).await?;
            let n = h.len();
            lignes.set(Some((nom, h)));
            Ok(format!("{n} ligne(s) d'historique."))
        });
    };
    view! {
        <section class="fgc-section" aria-labelledby="rf-dossier">
            <h2 id="rf-dossier" class="vs-section-titre">"Ce qui a été repris pour un élève"</h2>
            <RetourEcriture ecriture=ecr/>
            <form class="fgc-formulaire" on:submit=chercher>
                <ChampTexte id="rf-recherche" libelle="Nom de l'élève" valeur=recherche/>
                <Bouton soumettre=true en_cours=ecr.en_cours>"Chercher"</Bouton>
            </form>
            <ul>
                {move || trouves.get().into_iter().map(|(id, nom)| {
                    let n = nom.clone();
                    view! { <li><Bouton variante=Variante::Discret on_click=Callback::new(move |_| voir(id, n.clone()))>{nom}</Bouton></li> }
                }).collect_view()}
            </ul>
            {move || lignes.get().map(|(nom, l)| {
                if l.is_empty() {
                    return view! { <p>{format!("Rien n'a été repris pour {nom}.")}</p> }.into_any();
                }
                let corps = l.into_iter().map(|x| view! {
                    <tr>
                        <td>{domaine(&x.domaine).map_or(x.domaine.clone(), |d| d.libelle.to_string())}</td>
                        <td>{modele::quand(&x)}</td>
                        <td>{x.libelle.unwrap_or_default()}</td>
                        <td>{modele::valeur(x.valeur, x.nombre)}</td>
                        <td>{x.detail.unwrap_or_default()}</td>
                    </tr>
                }).collect_view();
                view! {
                    <table>
                        <caption>{format!("Historique repris de {nom}")}</caption>
                        <thead><tr><th scope="col">"Donnée"</th><th scope="col">"Quand"</th><th scope="col">"Intitulé"</th><th scope="col">"Valeur"</th><th scope="col">"Détail"</th></tr></thead>
                        <tbody>{corps}</tbody>
                    </table>
                }.into_any()
            })}
        </section>
    }
}
